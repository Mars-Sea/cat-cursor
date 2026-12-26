import type { VercelRequest, VercelResponse } from '@vercel/node';
import {
  clearAdminSessionCookie,
  getAdminSecret,
  isAdminAuthenticated,
  isAdminConfigured,
  setAdminSessionCookie,
  verifyAdminSecretInput,
} from '../_lib/adminAuth.js';

export default async function handler(req: VercelRequest, res: VercelResponse) {
  res.setHeader('Cache-Control', 'no-store');

  if (req.method === 'GET') {
    const configured = isAdminConfigured();
    return res.status(200).json({
      configured,
      authenticated: configured ? isAdminAuthenticated(req) : false,
    });
  }

  if (req.method === 'POST') {
    const secret = getAdminSecret();
    if (!secret) {
      return res.status(503).json({
        error: 'ADMIN_SECRET is not configured on the server.',
        configured: false,
        authenticated: false,
      });
    }
    const body = (req.body ?? {}) as { secret?: unknown };
    const candidate = typeof body.secret === 'string' ? body.secret.trim() : '';
    if (!verifyAdminSecretInput(candidate)) {
      return res.status(401).json({
        error: 'Invalid admin password.',
        configured: true,
        authenticated: false,
      });
    }
    setAdminSessionCookie(req, res, secret);
    return res.status(200).json({ configured: true, authenticated: true });
  }

  if (req.method === 'DELETE') {
    clearAdminSessionCookie(req, res);
    return res.status(200).json({
      configured: isAdminConfigured(),
      authenticated: false,
    });
  }

  return res.status(405).json({ error: 'Method not allowed' });
}

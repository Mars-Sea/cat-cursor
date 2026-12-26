import type { VercelRequest, VercelResponse } from '@vercel/node';
import crypto from 'node:crypto';

export const ADMIN_COOKIE_NAME = 'pawcursor_admin';
const SESSION_TTL_MS = 7 * 24 * 60 * 60 * 1000; // 7 days

export function getAdminSecret(): string | null {
  const raw = (process.env.ADMIN_SECRET || '').trim();
  return raw.length > 0 ? raw : null;
}

export function isAdminConfigured(): boolean {
  return getAdminSecret() !== null;
}

function sha256Buffer(value: string): Buffer {
  return crypto.createHash('sha256').update(value, 'utf8').digest();
}

export function verifyAdminSecretInput(input: string): boolean {
  const secret = getAdminSecret();
  if (!secret || !input) return false;
  return crypto.timingSafeEqual(sha256Buffer(input), sha256Buffer(secret));
}

function signExpiry(expiresAt: number, secret: string): string {
  return crypto.createHmac('sha256', secret).update(`pawcursor-admin-v1:${expiresAt}`).digest('hex');
}

export function createSessionToken(secret: string): { token: string; maxAgeSeconds: number } {
  const expiresAt = Date.now() + SESSION_TTL_MS;
  const sig = signExpiry(expiresAt, secret);
  return {
    token: `${expiresAt}.${sig}`,
    maxAgeSeconds: Math.floor(SESSION_TTL_MS / 1000),
  };
}

function parseCookies(cookieHeader: string | undefined): Record<string, string> {
  const out: Record<string, string> = {};
  if (!cookieHeader) return out;
  for (const part of cookieHeader.split(';')) {
    const idx = part.indexOf('=');
    if (idx <= 0) continue;
    const key = part.slice(0, idx).trim();
    const val = part.slice(idx + 1).trim();
    if (key) out[key] = decodeURIComponent(val);
  }
  return out;
}

export function isAdminAuthenticated(req: VercelRequest): boolean {
  const secret = getAdminSecret();
  if (!secret) return false;
  const cookies = parseCookies(req.headers.cookie);
  const token = cookies[ADMIN_COOKIE_NAME];
  if (!token) return false;

  const dot = token.indexOf('.');
  if (dot <= 0) return false;
  const expStr = token.slice(0, dot);
  const sigHex = token.slice(dot + 1);
  if (!/^\d+$/.test(expStr) || !/^[0-9a-f]{64}$/i.test(sigHex)) return false;

  const expiresAt = Number(expStr);
  if (!Number.isFinite(expiresAt) || expiresAt <= Date.now()) return false;

  const expectedHex = signExpiry(expiresAt, secret);
  const a = Buffer.from(sigHex, 'hex');
  const b = Buffer.from(expectedHex, 'hex');
  if (a.length !== b.length) return false;
  return crypto.timingSafeEqual(a, b);
}

function isSecureRequest(req: VercelRequest): boolean {
  const proto = req.headers['x-forwarded-proto'];
  if (typeof proto === 'string' && proto.split(',')[0].trim() === 'https') return true;
  return process.env.VERCEL === '1';
}

export function setAdminSessionCookie(req: VercelRequest, res: VercelResponse, secret: string) {
  const { token, maxAgeSeconds } = createSessionToken(secret);
  const parts = [
    `${ADMIN_COOKIE_NAME}=${encodeURIComponent(token)}`,
    'Path=/api',
    'HttpOnly',
    'SameSite=Strict',
    `Max-Age=${maxAgeSeconds}`,
  ];
  if (isSecureRequest(req)) parts.push('Secure');
  res.setHeader('Set-Cookie', parts.join('; '));
}

export function clearAdminSessionCookie(req: VercelRequest, res: VercelResponse) {
  const parts = [
    `${ADMIN_COOKIE_NAME}=`,
    'Path=/api',
    'HttpOnly',
    'SameSite=Strict',
    'Max-Age=0',
  ];
  if (isSecureRequest(req)) parts.push('Secure');
  res.setHeader('Set-Cookie', parts.join('; '));
}

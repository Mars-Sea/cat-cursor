import type { VercelRequest, VercelResponse } from '@vercel/node';
import { getSupabase } from '../../_lib/supabase.js';

export default async function handler(req: VercelRequest, res: VercelResponse) {
  if (req.method !== 'POST') {
    return res.status(405).json({ error: 'Method not allowed' });
  }
  const id = typeof req.query.id === 'string' ? req.query.id : '';
  if (!id) {
    return res.status(400).json({ error: 'Missing pet id' });
  }
  const delta = (req.body as { delta?: number } | undefined)?.delta === -1 ? -1 : 1;
  const supabase = getSupabase();
  if (!supabase) {
    return res.status(200).json({ cloud: false, likes: null });
  }
  const { data, error } = await supabase.rpc('increment_pet_likes', { pet_id: id, delta });
  if (error) {
    return res.status(500).json({ error: error.message });
  }
  return res.status(200).json({ cloud: true, likes: Number(data ?? 0) });
}

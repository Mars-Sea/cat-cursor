-- PawCursor Community Pet Marketplace Schema for Supabase (Free Tier)
-- Run this once in Supabase SQL Editor.

create table if not exists public.marketplace_pets (
  id text primary key,
  slug text not null,
  name text not null,
  author text not null default 'Community',
  description text not null default '',
  kind text not null check (kind in ('rig', 'sheet')),
  voice text not null default 'MEOW!',
  nest_style text not null default 'cushion',
  gait text not null default 'step',
  actions_count integer not null default 0,
  toml_text text,
  sheet_json text,
  sheet_filename text,
  sheet_url text,
  preview_url text,
  downloads integer not null default 0,
  likes integer not null default 0,
  created_at timestamptz not null default now()
);

create index if not exists marketplace_pets_created_idx on public.marketplace_pets (created_at desc);
create index if not exists marketplace_pets_likes_idx on public.marketplace_pets (likes desc);
create index if not exists marketplace_pets_downloads_idx on public.marketplace_pets (downloads desc);

-- Atomic counter RPC helpers used by Vercel Serverless API routes
create or replace function public.increment_pet_downloads(pet_id text)
returns integer
language plpgsql
security definer
as $$
declare
  next_val integer;
begin
  update public.marketplace_pets
  set downloads = downloads + 1
  where id = pet_id
  returning downloads into next_val;
  return coalesce(next_val, 0);
end;
$$;

create or replace function public.increment_pet_likes(pet_id text, delta integer default 1)
returns integer
language plpgsql
security definer
as $$
declare
  next_val integer;
begin
  update public.marketplace_pets
  set likes = greatest(0, likes + delta)
  where id = pet_id
  returning likes into next_val;
  return coalesce(next_val, 0);
end;
$$;

-- Create a public Storage bucket named "pet-assets" for sprite sheets & sticker previews
insert into storage.buckets (id, name, public, file_size_limit, allowed_mime_types)
values (
  'pet-assets',
  'pet-assets',
  true,
  12582912,
  array['image/png', 'image/webp']
)
on conflict (id) do nothing;

-- Allow public read on marketplace_pets (writes happen via Vercel API with service role key)
alter table public.marketplace_pets enable row level security;

drop policy if exists "Public read marketplace pets" on public.marketplace_pets;
create policy "Public read marketplace pets"
  on public.marketplace_pets
  for select
  using (true);

drop policy if exists "Public read pet assets" on storage.objects;
create policy "Public read pet assets"
  on storage.objects
  for select
  using (bucket_id = 'pet-assets');

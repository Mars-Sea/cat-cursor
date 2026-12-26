# PawCursor Official Website & Pet Marketplace

This directory contains the interactive official website and community pet marketplace for **PawCursor（爪爪光标）**, powered by the real Rust core compiled to WebAssembly (`public/wasm/cat_cursor_wasm.wasm`) and rendered via WebGL2 (1:1 port of `src/figure.wgsl`).

## Local Development

```bash
# 1. Sync audio cues, SKILL.md, and built-in/example pets from the repo root
npm run sync-assets

# 2. (Optional, only after changing Rust core in ../src or ../wasm)
../scripts/build-wasm.sh

# 3. Install dependencies and start the dev server
npm install
npm run dev
```

Without cloud environment variables, the marketplace runs seamlessly in **Local Preview Mode** with all built-in & example pets plus browser-local publishing, liking, and `.zip` downloading.

## Free Deployment on Vercel + Supabase

### 1. Create a Free Supabase Project (3 minutes)

1. Go to [supabase.com](https://supabase.com/) and create a free project.
2. Open **SQL Editor**, paste and run `supabase/schema.sql`. This creates:
   - `public.marketplace_pets` table
   - Atomic `increment_pet_downloads` / `increment_pet_likes` RPC functions
   - Public storage bucket `pet-assets` (for spritesheets and sticker thumbnails)
3. Copy from **Project Settings → API**:
   - `Project URL` → `SUPABASE_URL`
   - `service_role` secret key → `SUPABASE_SERVICE_ROLE_KEY`

### 2. Deploy on Free Vercel Hobby

1. Import this GitHub repository in [vercel.com](https://vercel.com/).
2. Set **Root Directory** to `web`.
3. Add environment variables in Vercel Project Settings:
   - `SUPABASE_URL`
   - `SUPABASE_SERVICE_ROLE_KEY`
   - `ADMIN_SECRET` *(recommended)* — server-only admin password to unlock editing/deleting community pets in the marketplace (visit `/?admin=1` or click the shield icon in the footer)
   - `VITE_DOWNLOAD_PROXY_PREFIX` *(optional)* — override the default China GitHub Release download mirror prefix (defaults to `https://ghfast.top/`)
   - `VITE_DOWNLOAD_PROXY_FALLBACK_PREFIX` *(optional)* — override the backup download mirror prefix (defaults to `https://gh-proxy.com/` when no custom primary proxy is set)
4. Deploy! Because `public/wasm/cat_cursor_wasm.wasm` is prebuilt, Vercel only runs `npm run build` (~5 seconds) with zero Rust toolchain needed on Vercel.

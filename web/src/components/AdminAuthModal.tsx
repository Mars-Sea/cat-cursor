import { useEffect, useState, type FormEvent } from 'react';
import { Lock, LogOut, ShieldCheck, X } from 'lucide-react';
import { COPY, type Lang } from '../i18n/translations';

interface Props {
  open: boolean;
  lang: Lang;
  cloudEnabled: boolean;
  adminConfigured: boolean;
  isAdmin: boolean;
  onClose: () => void;
  onUnlock: (secret: string) => Promise<void>;
  onLogout: () => Promise<void>;
}

export function AdminAuthModal({
  open,
  lang,
  cloudEnabled,
  adminConfigured,
  isAdmin,
  onClose,
  onUnlock,
  onLogout,
}: Props) {
  const t = COPY[lang].admin;
  const closeLabel = COPY[lang].modal.close;
  const [secret, setSecret] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) {
      setSecret('');
      setError(null);
      setBusy(false);
      return;
    }
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onClose]);

  if (!open) return null;

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    setError(null);
    setBusy(true);
    try {
      await onUnlock(secret);
      setSecret('');
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Unlock failed');
    } finally {
      setBusy(false);
    }
  };

  const handleLogout = async () => {
    setBusy(true);
    try {
      await onLogout();
      onClose();
    } finally {
      setBusy(false);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-[#11161d]/45 p-4 backdrop-blur-[2px]"
      onClick={onClose}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label={t.title}
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-md overflow-hidden rounded-2xl border border-[var(--border-hairline)] bg-[var(--bg-surface)] shadow-2xl"
      >
        <div className="flex items-center justify-between border-b border-[var(--border-hairline)] px-5 py-3.5">
          <div className="flex items-center gap-2 font-bold text-[var(--text-primary)]">
            {isAdmin ? (
              <ShieldCheck className="h-4 w-4 text-[var(--success)]" />
            ) : (
              <Lock className="h-4 w-4 text-[var(--accent)]" />
            )}
            <span>{t.title}</span>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label={closeLabel}
            className="rounded-lg p-1 text-[var(--text-secondary)] transition-colors duration-150 hover:bg-[var(--bg-subtle)] hover:text-[var(--text-primary)]"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="p-5">
          {isAdmin ? (
            <div className="space-y-4">
              <p className="type-sm rounded-xl border border-[var(--success)]/25 bg-[var(--success-soft)] px-3.5 py-2.5 text-[var(--success)]">
                {t.bannerText}
              </p>
              <div className="flex justify-end gap-2">
                <button
                  type="button"
                  onClick={onClose}
                  className="rounded-full border border-[var(--border-hairline)] px-4 py-2 type-sm font-medium text-[var(--text-secondary)] transition-colors duration-150 hover:text-[var(--text-primary)]"
                >
                  {closeLabel}
                </button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={handleLogout}
                  className="inline-flex items-center gap-1.5 rounded-full bg-[var(--danger)] px-4 py-2 type-sm font-semibold text-white transition-opacity duration-150 hover:opacity-90 disabled:opacity-60"
                >
                  <LogOut className="h-3.5 w-3.5" />
                  <span>{t.logoutBtn}</span>
                </button>
              </div>
            </div>
          ) : cloudEnabled && !adminConfigured ? (
            <div className="space-y-4">
              <p className="type-sm rounded-xl border border-[var(--danger)]/25 bg-[var(--danger-soft)] px-3.5 py-2.5 text-[var(--danger)]">
                {t.notConfigured}
              </p>
              <div className="flex justify-end">
                <button
                  type="button"
                  onClick={onClose}
                  className="rounded-full border border-[var(--border-hairline)] px-4 py-2 type-sm font-medium text-[var(--text-primary)] hover:bg-[var(--bg-subtle)]"
                >
                  {closeLabel}
                </button>
              </div>
            </div>
          ) : (
            <form onSubmit={handleSubmit} className="space-y-4">
              <p className="type-sm text-[var(--text-secondary)]">
                {cloudEnabled ? t.descCloud : t.descLocal}
              </p>

              {cloudEnabled && (
                <div>
                  <label className="type-sm block font-medium text-[var(--text-primary)]">
                    {t.passwordLabel}
                  </label>
                  <input
                    type="password"
                    autoFocus
                    autoComplete="current-password"
                    value={secret}
                    onChange={(e) => setSecret(e.target.value)}
                    placeholder={t.passwordPlaceholder}
                    className="mt-1.5 w-full rounded-xl border border-[var(--border-hairline)] bg-[var(--bg-page)] px-3.5 py-2 type-sm text-[var(--text-primary)] outline-none transition-colors duration-150 focus:border-[var(--accent)]"
                  />
                </div>
              )}

              {error && (
                <p className="type-sm rounded-lg border border-[var(--danger)]/25 bg-[var(--danger-soft)] px-3 py-2 text-[var(--danger)]">
                  {error}
                </p>
              )}

              <div className="flex justify-end gap-2">
                <button
                  type="button"
                  onClick={onClose}
                  className="rounded-full border border-[var(--border-hairline)] px-4 py-2 type-sm font-medium text-[var(--text-secondary)] transition-colors duration-150 hover:text-[var(--text-primary)]"
                >
                  {t.cancel}
                </button>
                <button
                  type="submit"
                  disabled={busy || (cloudEnabled && !secret.trim())}
                  className="rounded-full bg-[var(--accent)] px-4 py-2 type-sm font-semibold text-white transition-colors duration-150 hover:bg-[var(--accent-hover)] disabled:opacity-50"
                >
                  {busy ? t.verifying : cloudEnabled ? t.unlockBtn : t.unlockLocalBtn}
                </button>
              </div>
            </form>
          )}
        </div>
      </div>
    </div>
  );
}

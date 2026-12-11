import { useCallback, useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import Button from '../ui/Button';
import Input from '../ui/Input';
import Switch from '../ui/Switch';
import Text from '../ui/Text';
import { TextColors, TextVariants } from '../../types/typography';
import type { SecretPrompt } from '../../store/usePublishStore';

interface SftpSecretModalProps {
  isOpen: boolean;
  /** Kept after an answer, so the closing dialog still shows its text. */
  prompt: SecretPrompt | null;
  /** Whether the OS credential store can keep it (Remember is hidden otherwise). */
  canRemember: boolean;
}

const SECONDARY_BUTTON =
  'bg-bg-primary shadow-transparent hover:bg-bg-primary text-white shadow-none focus:outline-hidden focus:ring-0';

/**
 * Asks an SFTP server's password or key passphrase. It is used for this connection only, or kept
 * in the OS credential store when Remember is ticked (off by default); the field is emptied when
 * the dialog closes.
 */
export default function SftpSecretModal({ isOpen, prompt, canRemember }: SftpSecretModalProps) {
  const { t } = useTranslation();
  const [isMounted, setIsMounted] = useState(false);
  const [show, setShow] = useState(false);
  const [secret, setSecret] = useState('');
  const [remember, setRemember] = useState(false);

  useEffect(() => {
    if (isOpen) {
      setIsMounted(true);
      const timer = setTimeout(() => setShow(true), 10);
      return () => clearTimeout(timer);
    }
    setShow(false);
    setSecret('');
    setRemember(false);
    const timer = setTimeout(() => setIsMounted(false), 300);
    return () => clearTimeout(timer);
  }, [isOpen]);

  const cancel = useCallback(() => prompt?.answer(null), [prompt]);
  const submit = useCallback(() => {
    if (secret) prompt?.answer({ secret, rememberSecret: canRemember && remember });
  }, [canRemember, prompt, remember, secret]);

  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLDivElement>) => {
      if (e.key !== 'Enter' && e.key !== 'Escape') return;
      e.preventDefault();
      e.stopPropagation();
      e.nativeEvent.stopImmediatePropagation();
      if (e.key === 'Enter') submit();
      else cancel();
    },
    [cancel, submit],
  );

  if (!isMounted || !prompt) {
    return null;
  }
  const { server, isPassphrase, refused } = prompt;
  const account = `${server.user}@${server.host}`;

  return (
    <div
      aria-labelledby="sftp-secret-modal-title"
      aria-modal="true"
      className={`
        fixed inset-0 flex items-center justify-center z-50
        bg-black/30 backdrop-blur-xs
        transition-opacity duration-300 ease-in-out
        ${show ? 'opacity-100' : 'opacity-0'}
      `}
      onClick={cancel}
      role="dialog"
    >
      <div
        className={`
          bg-surface rounded-lg shadow-xl p-6 w-full max-w-md
          transform transition-all duration-300 ease-out
          ${show ? 'scale-100 opacity-100 translate-y-0' : 'scale-95 opacity-0 -translate-y-4'}
        `}
        onClick={(e: React.MouseEvent) => e.stopPropagation()}
        onKeyDown={handleKeyDown}
      >
        <Text variant={TextVariants.title} id="sftp-secret-modal-title" className="mb-4">
          {isPassphrase ? t('export.publish.sftp.passphraseTitle') : t('export.publish.sftp.passwordTitle')}
        </Text>
        <Text className="mb-4 break-all">
          {isPassphrase
            ? t('export.publish.sftp.passphraseMessage', { server: server.name })
            : t('export.publish.sftp.passwordMessage', { account })}
        </Text>
        {refused && (
          <Text variant={TextVariants.small} color={TextColors.error} className="mb-3">
            {refused === 'remembered'
              ? t('export.publish.sftp.rememberedRefused')
              : isPassphrase
                ? t('export.publish.sftp.passphraseRefused')
                : t('export.publish.sftp.passwordRefused')}
          </Text>
        )}
        <Input autoFocus onChange={(e) => setSecret(e.target.value)} type="password" value={secret} />
        {canRemember && (
          <Switch
            className="mt-4"
            id="sftp-secret-remember"
            label={t('export.publish.sftp.remember')}
            checked={remember}
            onChange={setRemember}
          />
        )}
        <div className="flex justify-end gap-3 mt-6">
          <Button className={SECONDARY_BUTTON} onClick={cancel} variant="ghost">
            {t('modals.confirm.cancel')}
          </Button>
          <Button className="focus:outline-hidden focus:ring-0 focus:ring-offset-0" disabled={!secret} onClick={submit}>
            {t('export.publish.sftp.signIn')}
          </Button>
        </div>
      </div>
    </div>
  );
}

import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { useTranslation } from 'react-i18next';
import { Invokes } from '../components/ui/AppProperties';
import { SftpProblem, SftpServer } from '../components/ui/ExportImportProperties';
import type { PublishQuestion } from './useAlbumPublishing';

/** What a connection signs in with: a secret the user just typed, if any. */
export interface SftpAccess {
  secret: string | null;
  rememberSecret: boolean;
}

export const NO_ACCESS: SftpAccess = { secret: null, rememberSecret: false };

/** The password or passphrase prompt; the modal is open while it is set. */
export interface SecretPrompt {
  server: SftpServer;
  /** A key file's passphrase rather than the account's password. */
  isPassphrase: boolean;
  /** Why it asks again: the server refused the last one (`remembered`: the remembered one). */
  refused: 'typed' | 'remembered' | null;
  answer(access: SftpAccess | null): void;
}

const isSftpProblem = (error: unknown): error is SftpProblem =>
  typeof error === 'object' && error !== null && 'sftp' in error;

/** An error as text: commands reject with a string; `withAccess` throws an `Error`. */
export const errorText = (error: unknown) => (error instanceof Error ? error.message : String(error));

/**
 * Connects to SFTP servers on the user's terms (Plan item 77 phase 2): a host never seen is
 * trusted only after the user compared its fingerprint; a changed or revoked host key stops the
 * connection; a password or passphrase is asked when needed and kept only for this connection,
 * or in the OS credential store when the user ticks Remember.
 */
export function useSftpAccess(ask: (request: Omit<PublishQuestion, 'answer'>) => Promise<boolean>) {
  const { t } = useTranslation();
  const [secretPrompt, setSecretPrompt] = useState<SecretPrompt | null>(null);
  const [isSecretPromptOpen, setIsSecretPromptOpen] = useState(false);
  const [canRemember, setCanRemember] = useState(false);

  useEffect(() => {
    invoke<boolean>(Invokes.CanRememberSftpSecrets)
      .then(setCanRemember)
      .catch(() => setCanRemember(false));
  }, []);

  const askSecret = (server: SftpServer, refused: SecretPrompt['refused']) =>
    new Promise<SftpAccess | null>((resolve) => {
      let answered = false;
      setIsSecretPromptOpen(true);
      setSecretPrompt({
        server,
        isPassphrase: server.signIn.method !== 'password',
        refused,
        answer: (access) => {
          if (answered) return;
          answered = true;
          setIsSecretPromptOpen(false);
          resolve(access);
        },
      });
    });

  /**
   * Runs `attempt` until it gets through, answering what the server asks on the way. Resolves to
   * its result and the access that worked (to connect again for the same task), or `null` when
   * the user stopped. Throws an `Error` for a problem the user cannot answer.
   */
  const withAccess = async <T>(
    server: SftpServer,
    attempt: (access: SftpAccess) => Promise<T>,
    firstAccess = NO_ACCESS,
  ): Promise<{ result: T; access: SftpAccess } | null> => {
    let access = firstAccess;
    for (;;) {
      try {
        return { result: await attempt(access), access };
      } catch (error) {
        if (!isSftpProblem(error)) throw error;
        switch (error.sftp) {
          case 'unknownHost': {
            const trusted = await ask({
              title: t('export.publish.sftp.unknownHostTitle'),
              message: t('export.publish.sftp.unknownHostMessage', {
                host: error.host,
                fingerprint: error.fingerprint,
              }),
              confirmText: t('export.publish.sftp.trustHost'),
              cancelText: t('modals.confirm.cancel'),
            });
            if (!trusted) return null;
            await invoke(Invokes.TrustSftpHost, { serverId: error.serverId, key: error.key });
            break;
          }
          case 'needsSecret':
          case 'signInFailed': {
            const refused = error.sftp === 'needsSecret' ? null : error.remembered ? 'remembered' : 'typed';
            const typed = await askSecret(server, refused);
            if (!typed) return null;
            access = typed;
            break;
          }
          case 'hostKeyChanged':
            throw new Error(t('export.publish.sftp.hostKeyChanged', { host: error.host }));
          case 'hostKeyRevoked':
            throw new Error(t('export.publish.sftp.hostKeyRevoked', { host: error.host }));
          case 'failed':
            throw new Error(error.message);
        }
      }
    }
  };

  return { withAccess, secretPrompt, isSecretPromptOpen, canRemember };
}

export type SftpAccessControl = ReturnType<typeof useSftpAccess>;

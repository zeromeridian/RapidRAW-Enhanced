import { invoke } from '@tauri-apps/api/core';
import i18n from 'i18next';
import { Invokes } from '../components/ui/AppProperties';
import { SftpProblem, SftpServer } from '../components/ui/ExportImportProperties';
import { askPublishQuestion, SecretPrompt, SftpAccess, usePublishStore } from '../store/usePublishStore';

export const NO_ACCESS: SftpAccess = { secret: null, rememberSecret: false };

const isSftpProblem = (error: unknown): error is SftpProblem =>
  typeof error === 'object' && error !== null && 'sftp' in error;

/** An error as text: commands reject with a string; `withSftpAccess` throws an `Error`. */
export const errorText = (error: unknown) => (error instanceof Error ? error.message : String(error));

/** Asks the server's password or passphrase in `PublishDialogs`; `null` when the user stopped. */
const askSecret = (server: SftpServer, refused: SecretPrompt['refused']) =>
  new Promise<SftpAccess | null>((resolve) => {
    let answered = false;
    usePublishStore.setState({
      isSecretPromptOpen: true,
      secretPrompt: {
        server,
        isPassphrase: server.signIn.method !== 'password',
        refused,
        answer: (access) => {
          if (answered) return;
          answered = true;
          usePublishStore.setState({ isSecretPromptOpen: false });
          resolve(access);
        },
      },
    });
  });

/**
 * Connects to an SFTP server on the user's terms (Plan item 77 phase 2): a host never seen is trusted only after
 * the user compared its fingerprint; a changed or revoked host key stops the connection; a password or passphrase
 * is asked when needed and kept only for this connection, or in the OS credential store when the user ticks
 * Remember. Runs `attempt` until it gets through and resolves to its result and the access that worked (to connect
 * again for the same task), or `null` when the user stopped. Throws an `Error` for a problem the user cannot answer.
 */
export const withSftpAccess = async <T>(
  server: SftpServer,
  attempt: (access: SftpAccess) => Promise<T>,
  firstAccess = NO_ACCESS,
): Promise<{ result: T; access: SftpAccess } | null> => {
  const t = i18n.t.bind(i18n);
  let access = firstAccess;
  for (;;) {
    try {
      return { result: await attempt(access), access };
    } catch (error) {
      if (!isSftpProblem(error)) throw error;
      switch (error.sftp) {
        case 'unknownHost': {
          const trusted = await askPublishQuestion({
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

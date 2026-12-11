import { create } from 'zustand';
import { PublishedAlbum, SftpServer } from '../components/ui/ExportImportProperties';

/** A question a Publish asks before it writes or deletes anything. */
export interface PublishQuestion {
  title: string;
  message: string;
  confirmText: string;
  cancelText: string;
  confirmVariant?: string;
  answer(confirmed: boolean): void;
}

/** What a connection signs in with: a secret the user just typed, if any. */
export interface SftpAccess {
  secret: string | null;
  rememberSecret: boolean;
}

/** The password or passphrase prompt; the modal is open while it is set. */
export interface SecretPrompt {
  server: SftpServer;
  /** A key file's passphrase rather than the account's password. */
  isPassphrase: boolean;
  /** Why it asks again: the server refused the last one (`remembered`: the remembered one). */
  refused: 'typed' | 'remembered' | null;
  answer(access: SftpAccess | null): void;
}

/**
 * Publish's state shared by everything that starts it (Plan items 123, 133): the Export panel, the Publish bar
 * and the album right-click menu. `PublishDialogs` shows the questions and the password prompt.
 */
interface PublishStoreState {
  /** Kept after an answer, so the closing dialog still shows its text. */
  question: PublishQuestion | null;
  isAsking: boolean;
  /** Kept after an answer, like `question`. */
  secretPrompt: SecretPrompt | null;
  isSecretPromptOpen: boolean;
  /** The saved SFTP servers, to name an album's destination. */
  servers: SftpServer[];
  /** The album a Publish runs for, from its start until its `album-published` event. */
  publishingAlbumId: string | null;
  /** Every published album by id, for the album list (`refreshPublishedAlbums`). */
  publishedAlbums: ReadonlyMap<string, PublishedAlbum>;
}

export const usePublishStore = create<PublishStoreState>(() => ({
  question: null,
  isAsking: false,
  secretPrompt: null,
  isSecretPromptOpen: false,
  servers: [],
  publishingAlbumId: null,
  publishedAlbums: new Map(),
}));

/** Asks `request` in `PublishDialogs` and resolves to the answer. */
export const askPublishQuestion = (request: Omit<PublishQuestion, 'answer'>) =>
  new Promise<boolean>((resolve) => {
    let answered = false;
    usePublishStore.setState({
      isAsking: true,
      question: {
        ...request,
        answer: (confirmed) => {
          // The modal closes after a confirm too; the first answer counts.
          if (answered) return;
          answered = true;
          usePublishStore.setState({ isAsking: false });
          resolve(confirmed);
        },
      },
    });
  });

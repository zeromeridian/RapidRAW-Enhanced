import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';
import { useTranslation } from 'react-i18next';
import { toast } from 'react-toastify';
import Button from '../ui/Button';
import Dropdown from '../ui/Dropdown';
import Input from '../ui/Input';
import SegmentedSwitch from '../ui/SegmentedSwitch';
import Text from '../ui/Text';
import { Invokes } from '../ui/AppProperties';
import { ForgottenHost, SftpDestination, SftpServer, SftpSignIn } from '../ui/ExportImportProperties';
import { TextColors, TextVariants } from '../../types/typography';
import { errorText, type SftpAccessControl } from '../../hooks/useSftpAccess';
import type { AlbumPublishing } from '../../hooks/useAlbumPublishing';

interface SftpDestinationModalProps {
  isOpen: boolean;
  /** The album's current SFTP destination, if it has one. */
  initial: SftpDestination | null;
  ask: AlbumPublishing['ask'];
  withAccess: SftpAccessControl['withAccess'];
  onChoose(destination: SftpDestination): void;
  onClose(): void;
}

type Method = SftpSignIn['method'];

/** A server being added or changed: the form's fields as typed. */
interface ServerDraft {
  id: string;
  isNew: boolean;
  name: string;
  host: string;
  port: string;
  user: string;
  method: Method;
  keyPath: string;
  remembersSecret: boolean;
}

const DEFAULT_PORT = '22';

const SECONDARY_BUTTON =
  'bg-bg-primary shadow-transparent hover:bg-bg-primary text-white shadow-none focus:outline-hidden focus:ring-0';

const draftOf = (server: SftpServer): ServerDraft => ({
  id: server.id,
  isNew: false,
  name: server.name,
  host: server.host,
  port: String(server.port),
  user: server.user,
  method: server.signIn.method,
  keyPath: server.signIn.method === 'keyFile' ? server.signIn.path : '',
  remembersSecret: server.remembersSecret,
});

const newDraft = (): ServerDraft => ({
  id: crypto.randomUUID(),
  isNew: true,
  name: '',
  host: '',
  port: DEFAULT_PORT,
  user: '',
  method: 'sshKeys',
  keyPath: '',
  remembersSecret: false,
});

const serverOf = (draft: ServerDraft): SftpServer => ({
  id: draft.id,
  name: draft.name.trim(),
  host: draft.host.trim(),
  port: Number(draft.port),
  user: draft.user.trim(),
  signIn: draft.method === 'keyFile' ? { method: 'keyFile', path: draft.keyPath } : { method: draft.method },
  remembersSecret: draft.remembersSecret,
});

/**
 * Set Up Publishing to an SFTP server (Plan item 77 phase 2): pick a saved server, or add, change
 * or remove one, and name the folder the album publishes into. Servers hold no password: it is
 * asked when needed, or kept in the OS credential store when the user ticks Remember.
 */
export default function SftpDestinationModal({
  isOpen,
  initial,
  ask,
  withAccess,
  onChoose,
  onClose,
}: SftpDestinationModalProps) {
  const { t } = useTranslation();
  const [isMounted, setIsMounted] = useState(false);
  const [show, setShow] = useState(false);
  const [servers, setServers] = useState<SftpServer[]>([]);
  const [serverId, setServerId] = useState<string | null>(null);
  const [folder, setFolder] = useState('');
  const [draft, setDraft] = useState<ServerDraft | null>(null);
  const [isBusy, setIsBusy] = useState(false);
  const [isTesting, setIsTesting] = useState(false);
  // The last Test Connection got through with the server and folder as they are.
  const [testPassed, setTestPassed] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const initialRef = useRef(initial);
  initialRef.current = initial;

  const loadServers = useCallback(async () => {
    const loaded = await invoke<SftpServer[]>(Invokes.GetSftpServers);
    setServers(loaded);
    return loaded;
  }, []);

  useEffect(() => {
    if (!isOpen) {
      setShow(false);
      const timer = setTimeout(() => setIsMounted(false), 300);
      return () => clearTimeout(timer);
    }
    // Read once per opening: a refresh of the album behind the dialog must not reset it.
    const start = initialRef.current;
    setIsMounted(true);
    setFolder(start?.folder ?? '');
    setDraft(null);
    setTestPassed(false);
    setProblem(null);
    loadServers()
      .then((loaded) => {
        const known = loaded.find((server) => server.id === start?.serverId) ?? loaded[0];
        setServerId(known?.id ?? null);
        if (!known) setDraft(newDraft());
      })
      .catch((error) => setProblem(errorText(error)));
    const timer = setTimeout(() => setShow(true), 10);
    return () => clearTimeout(timer);
  }, [isOpen, loadServers]);

  const server = servers.find((known) => known.id === serverId) ?? null;

  const run = async (work: () => Promise<void>) => {
    setIsBusy(true);
    setProblem(null);
    try {
      await work();
    } catch (error) {
      setProblem(errorText(error));
    } finally {
      setIsBusy(false);
    }
  };

  const editDraft = (change: Partial<ServerDraft>) => {
    setDraft((current) => (current ? { ...current, ...change } : current));
    setTestPassed(false);
  };

  const chooseKeyFile = async () => {
    const path = await open({ title: t('export.publish.sftp.chooseKeyFile'), directory: false, multiple: false });
    if (typeof path === 'string') editDraft({ keyPath: path });
  };

  const saveDraft = () =>
    run(async () => {
      if (!draft) return;
      await invoke(Invokes.SaveSftpServer, { server: serverOf(draft) });
      await loadServers();
      setServerId(draft.id);
      setDraft(null);
    });

  const removeServer = async () => {
    if (!server) return;
    const confirmed = await ask({
      title: t('export.publish.sftp.removeTitle'),
      message: t('export.publish.sftp.removeMessage', { server: server.name }),
      confirmText: t('export.publish.sftp.remove'),
      cancelText: t('modals.confirm.cancel'),
      confirmVariant: 'destructive',
    });
    if (!confirmed) return;
    await run(async () => {
      await invoke(Invokes.RemoveSftpServer, { serverId: server.id });
      const loaded = await loadServers();
      setServerId(loaded[0]?.id ?? null);
      if (loaded.length === 0) setDraft(newDraft());
    });
  };

  const forgetSecret = () =>
    run(async () => {
      if (!draft) return;
      await invoke(Invokes.ForgetSftpSecret, { serverId: draft.id });
      await loadServers();
      editDraft({ remembersSecret: false });
    });

  /** After the server's owner confirmed a new host key: the next connection shows it to compare. */
  const forgetHostKey = async () => {
    const saved = servers.find((known) => known.id === draft?.id);
    if (!saved) return;
    const confirmed = await ask({
      title: t('export.publish.sftp.forgetHostKeyTitle'),
      message: t('export.publish.sftp.forgetHostKeyMessage', { host: saved.host }),
      confirmText: t('export.publish.sftp.forget'),
      cancelText: t('modals.confirm.cancel'),
      confirmVariant: 'destructive',
    });
    if (!confirmed) return;
    await run(async () => {
      const forgotten = await invoke<ForgottenHost>(Invokes.ForgetSftpHost, { serverId: saved.id });
      const done =
        forgotten.removed > 0
          ? t('export.publish.sftp.hostKeyForgotten', { host: saved.host })
          : t('export.publish.sftp.noHostKeyRecorded', { host: saved.host });
      const userFile = forgotten.inUserKnownHosts
        ? ` ${t('export.publish.sftp.hostKeyInUserFile', { host: saved.host })}`
        : '';
      toast.info(done + userFile);
    });
  };

  const testConnection = async () => {
    if (!server) return;
    setTestPassed(false);
    setIsTesting(true);
    await run(async () => {
      const tested = await withAccess(server, (access) =>
        invoke(Invokes.TestSftpServer, { serverId: server.id, folder, ...access }),
      );
      // A secret remembered on the way shows in the server's details.
      await loadServers();
      setTestPassed(tested !== null);
    });
    setIsTesting(false);
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (e.key !== 'Escape') return;
    e.preventDefault();
    e.stopPropagation();
    e.nativeEvent.stopImmediatePropagation();
    if (draft && servers.length > 0) setDraft(null);
    else onClose();
  };

  if (!isMounted) {
    return null;
  }

  const methodOptions = [
    { value: 'sshKeys' as const, label: t('export.publish.sftp.signInSshKeys') },
    { value: 'keyFile' as const, label: t('export.publish.sftp.signInKeyFile') },
    { value: 'password' as const, label: t('export.publish.sftp.signInPassword') },
  ];
  const isDraftComplete =
    draft !== null &&
    draft.name.trim() !== '' &&
    draft.host.trim() !== '' &&
    draft.user.trim() !== '' &&
    Number.isInteger(Number(draft.port)) &&
    Number(draft.port) > 0 &&
    Number(draft.port) < 65536 &&
    (draft.method !== 'keyFile' || draft.keyPath !== '');

  const field = (label: string, input: React.ReactNode) => (
    <label className="block space-y-1">
      <Text variant={TextVariants.small} color={TextColors.secondary}>
        {label}
      </Text>
      {input}
    </label>
  );

  return (
    <div
      aria-labelledby="sftp-destination-modal-title"
      aria-modal="true"
      className={`
        fixed inset-0 flex items-center justify-center z-50
        bg-black/30 backdrop-blur-xs
        transition-opacity duration-300 ease-in-out
        ${show ? 'opacity-100' : 'opacity-0'}
      `}
      onClick={onClose}
      role="dialog"
    >
      <div
        className={`
          bg-surface rounded-lg shadow-xl p-6 w-full max-w-lg space-y-4
          transform transition-all duration-300 ease-out
          ${show ? 'scale-100 opacity-100 translate-y-0' : 'scale-95 opacity-0 -translate-y-4'}
        `}
        onClick={(e: React.MouseEvent) => e.stopPropagation()}
        onKeyDown={handleKeyDown}
      >
        <Text variant={TextVariants.title} id="sftp-destination-modal-title">
          {t('export.publish.sftp.title')}
        </Text>

        {draft ? (
          <div className="space-y-3 rounded-md bg-bg-primary p-3">
            {field(
              t('export.publish.sftp.name'),
              <Input autoFocus value={draft.name} onChange={(e) => editDraft({ name: e.target.value })} />,
            )}
            <div className="grid grid-cols-[1fr_6rem] gap-3">
              {field(
                t('export.publish.sftp.host'),
                <Input value={draft.host} onChange={(e) => editDraft({ host: e.target.value })} />,
              )}
              {field(
                t('export.publish.sftp.port'),
                <Input type="number" value={draft.port} onChange={(e) => editDraft({ port: e.target.value })} />,
              )}
            </div>
            {field(
              t('export.publish.sftp.user'),
              <Input value={draft.user} onChange={(e) => editDraft({ user: e.target.value })} />,
            )}
            {field(
              t('export.publish.sftp.signInWith'),
              <SegmentedSwitch
                options={methodOptions}
                value={draft.method}
                onChange={(method) => editDraft({ method })}
              />,
            )}
            {draft.method === 'sshKeys' && (
              <Text variant={TextVariants.small} color={TextColors.secondary}>
                {t('export.publish.sftp.signInSshKeysHint')}
              </Text>
            )}
            {draft.method === 'keyFile' && (
              <div className="flex items-center gap-2">
                <Text variant={TextVariants.small} className="flex-1 truncate font-mono" title={draft.keyPath}>
                  {draft.keyPath || t('export.publish.sftp.noKeyFile')}
                </Text>
                <Button className={SECONDARY_BUTTON} onClick={() => void chooseKeyFile()}>
                  {t('export.publish.sftp.chooseKeyFile')}
                </Button>
              </div>
            )}
            {draft.remembersSecret && (
              <div className="flex items-center gap-2">
                <Text variant={TextVariants.small} color={TextColors.secondary} className="flex-1">
                  {t('export.publish.sftp.secretRemembered')}
                </Text>
                <Button className={SECONDARY_BUTTON} disabled={isBusy} onClick={() => void forgetSecret()}>
                  {t('export.publish.sftp.forget')}
                </Button>
              </div>
            )}
            <div className="flex flex-wrap justify-end gap-3">
              {!draft.isNew && (
                <Button
                  className={`${SECONDARY_BUTTON} mr-auto`}
                  disabled={isBusy}
                  onClick={() => void forgetHostKey()}
                >
                  {t('export.publish.sftp.forgetHostKey')}
                </Button>
              )}
              {servers.length > 0 && (
                <Button className={SECONDARY_BUTTON} variant="ghost" onClick={() => setDraft(null)}>
                  {t('modals.confirm.cancel')}
                </Button>
              )}
              <Button disabled={!isDraftComplete || isBusy} onClick={() => void saveDraft()}>
                {t('export.publish.sftp.saveServer')}
              </Button>
            </div>
          </div>
        ) : (
          <div className="space-y-2">
            {field(
              t('export.publish.sftp.server'),
              <Dropdown
                options={servers.map((known) => ({
                  value: known.id,
                  label: `${known.name} (${known.user}@${known.host})`,
                }))}
                value={serverId}
                onChange={(id) => {
                  setServerId(id);
                  setTestPassed(false);
                }}
              />,
            )}
            <div className="flex flex-wrap gap-2">
              <Button className={SECONDARY_BUTTON} onClick={() => setDraft(newDraft())}>
                {t('export.publish.sftp.addServer')}
              </Button>
              <Button
                className={SECONDARY_BUTTON}
                disabled={!server}
                onClick={() => server && setDraft(draftOf(server))}
              >
                {t('export.publish.sftp.editServer')}
              </Button>
              <Button className={SECONDARY_BUTTON} disabled={!server || isBusy} onClick={() => void removeServer()}>
                {t('export.publish.sftp.remove')}
              </Button>
            </div>
          </div>
        )}

        {field(
          t('export.publish.sftp.folder'),
          <Input
            placeholder={t('export.publish.sftp.folderPlaceholder')}
            value={folder}
            onChange={(e) => {
              setFolder(e.target.value);
              setTestPassed(false);
            }}
          />,
        )}
        <Text variant={TextVariants.small} color={TextColors.secondary}>
          {t('export.publish.sftp.folderHint')}
        </Text>

        {problem ? (
          <Text variant={TextVariants.small} color={TextColors.error} className="break-all">
            {problem}
          </Text>
        ) : (
          testPassed && (
            <Text variant={TextVariants.small} color={TextColors.success}>
              {t('export.publish.sftp.testOk')}
            </Text>
          )
        )}

        <div className="flex flex-wrap items-center justify-between gap-3 pt-2">
          <Button
            className={SECONDARY_BUTTON}
            disabled={!server || draft !== null || isBusy}
            onClick={() => void testConnection()}
          >
            {isTesting ? t('export.publish.sftp.testing') : t('export.publish.sftp.test')}
          </Button>
          <div className="flex gap-3">
            <Button className={SECONDARY_BUTTON} variant="ghost" onClick={onClose}>
              {t('modals.confirm.cancel')}
            </Button>
            <Button
              disabled={!server || draft !== null || isBusy}
              onClick={() => server && onChoose({ serverId: server.id, folder: folder.trim() })}
            >
              {t('export.publish.sftp.publishHere')}
            </Button>
          </div>
        </div>
      </div>
    </div>
  );
}

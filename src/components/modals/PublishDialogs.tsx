import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import ConfirmModal from './ConfirmModal';
import SftpSecretModal from './SftpSecretModal';
import { Invokes } from '../ui/AppProperties';
import { usePublishStore } from '../../store/usePublishStore';

/**
 * Publish's questions and SFTP password prompt (`usePublishStore`), mounted once for every place that publishes:
 * the Export panel, the Publish bar and the album right-click menu. Rendered after the app's panels, so its
 * questions (trust a host, remove a server) show above the SFTP setup dialog.
 */
export default function PublishDialogs() {
  const { question, isAsking, secretPrompt, isSecretPromptOpen } = usePublishStore();
  const [canRemember, setCanRemember] = useState(false);

  useEffect(() => {
    invoke<boolean>(Invokes.CanRememberSftpSecrets)
      .then(setCanRemember)
      .catch(() => setCanRemember(false));
  }, []);

  return (
    <>
      <SftpSecretModal isOpen={isSecretPromptOpen} prompt={secretPrompt} canRemember={canRemember} />
      <ConfirmModal
        isOpen={isAsking}
        title={question?.title}
        message={question?.message}
        confirmText={question?.confirmText}
        cancelText={question?.cancelText}
        confirmVariant={question?.confirmVariant}
        onConfirm={() => question?.answer(true)}
        onClose={() => question?.answer(false)}
      />
    </>
  );
}

import { CloudUpload, FolderUp } from 'lucide-react';

/**
 * Where a published album goes (owner 2026-12-10): a folder-arrow for a folder, a cloud-arrow for an SFTP server.
 * Shown by the Export panel's Publish block and the Publish bar.
 */
export default function PublishDestinationIcon({ isSftp, className }: { isSftp: boolean; className?: string }) {
  const Icon = isSftp ? CloudUpload : FolderUp;
  return <Icon size={16} className={className} />;
}

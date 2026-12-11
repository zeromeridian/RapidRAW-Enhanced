import { CloudUpload, FolderUp } from 'lucide-react';

/**
 * Where a published album goes (owner 2026-12-10): a folder-arrow for a folder, a cloud-arrow for an SFTP server.
 * Shown by the Export panel's Publish block, the Publish bar and the album list.
 */
export default function PublishDestinationIcon({
  isSftp,
  size = 16,
  className,
}: {
  isSftp: boolean;
  size?: number;
  className?: string;
}) {
  const Icon = isSftp ? CloudUpload : FolderUp;
  return <Icon size={size} className={className} />;
}

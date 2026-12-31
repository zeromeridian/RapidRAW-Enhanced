import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import { useTranslation } from 'react-i18next';
import Input from '../../ui/Input';
import StackTopDropdown from '../../ui/StackTopDropdown';
import { Invokes } from '../../ui/AppProperties';
import LibraryList from './LibraryList';
import SettingsPage, { SettingsPageProps } from './SettingsPage';
import { FolderLocation, SettingSwitch } from './SettingControls';
import { useSettingsContext } from './SettingsContext';

interface CatalogMoveResult {
  databasePath: string;
  directory: string | null;
}

export default function LibrarySettings({ query }: SettingsPageProps) {
  const { t } = useTranslation();
  const { appSettings, onSettingsChange, osPlatform, updateSetting } = useSettingsContext();
  const [catalogLocation, setCatalogLocation] = useState('');
  const [catalogLocationMessage, setCatalogLocationMessage] = useState('');
  const [isMovingCatalog, setIsMovingCatalog] = useState(false);

  useEffect(() => {
    invoke<string>(Invokes.GetCatalogLocation).then(setCatalogLocation).catch(console.error);
  }, [appSettings?.catalogDirectory]);

  const moveCatalog = async (directory: string | null) => {
    setIsMovingCatalog(true);
    setCatalogLocationMessage('');
    try {
      const result = await invoke<CatalogMoveResult>(Invokes.MoveLibraryCatalog, { directory });
      await onSettingsChange({ ...appSettings, catalogDirectory: result.directory ?? undefined });
      setCatalogLocation(result.databasePath);
      setCatalogLocationMessage(t('settings.general.catalogMoveSuccess'));
    } catch (error) {
      console.error('Failed to move library catalog:', error);
      setCatalogLocationMessage(`${t('settings.general.catalogMoveFailed')}: ${error}`);
    } finally {
      setIsMovingCatalog(false);
    }
  };

  const handleChooseCatalogLocation = async () => {
    const selected = await openDialog({
      directory: true,
      multiple: false,
      defaultPath: appSettings?.catalogDirectory || undefined,
      title: t('settings.general.catalogChooseFolder'),
    });
    if (typeof selected === 'string') await moveCatalog(selected);
  };

  const isXmpSyncEnabled = appSettings?.enableXmpSync ?? true;

  return (
    <SettingsPage
      query={query}
      title={t('settings.categories.library')}
      sections={[
        {
          id: 'libraries',
          rows: [
            // Android keeps one library.
            osPlatform !== 'android' && {
              id: 'libraries',
              label: t('libraries.title'),
              description: t('libraries.description'),
              stacked: true,
              control: <LibraryList />,
            },
            osPlatform !== 'android' && {
              id: 'ask-for-library',
              label: t('libraries.askAtLaunch'),
              description: t('libraries.askAtLaunchDesc'),
              control: (
                <SettingSwitch
                  checked={appSettings?.askForLibraryAtLaunch ?? false}
                  id="ask-for-library-toggle"
                  label={t('libraries.askAtLaunch')}
                  onChange={(checked) => updateSetting('askForLibraryAtLaunch', checked)}
                />
              ),
            },
          ],
        },
        {
          id: 'library',
          rows: [
            {
              id: 'catalog-location',
              label: t('settings.general.catalogLocation'),
              description: t('settings.general.catalogLocationDesc'),
              stacked: true,
              control: (
                <FolderLocation
                  busy={isMovingCatalog}
                  busyText={t('settings.general.catalogMoving')}
                  canUseDefault={!!appSettings?.catalogDirectory}
                  chooseText={t('settings.general.catalogChooseFolder')}
                  message={catalogLocationMessage}
                  onChoose={handleChooseCatalogLocation}
                  onUseDefault={() => moveCatalog(null)}
                  path={catalogLocation || t('settings.general.catalogLocationLoading')}
                />
              ),
            },
            {
              id: 'xmp-sync',
              label: t('settings.general.xmpSync'),
              description: t('settings.general.xmpSyncDesc'),
              control: (
                <SettingSwitch
                  checked={isXmpSyncEnabled}
                  id="enable-xmp-sync-toggle"
                  label={t('settings.general.enableXmpSync')}
                  onChange={(checked) =>
                    onSettingsChange({
                      ...appSettings,
                      enableXmpSync: checked,
                      ...(checked ? {} : { createXmpIfMissing: false }),
                    })
                  }
                />
              ),
            },
            isXmpSyncEnabled && {
              id: 'create-xmp',
              label: t('settings.general.createXmp'),
              description: t('settings.general.createXmpDesc'),
              indent: true,
              control: (
                <SettingSwitch
                  checked={appSettings?.createXmpIfMissing ?? false}
                  id="create-xmp-missing-toggle"
                  label={t('settings.general.createXmpMissing')}
                  onChange={(checked) => updateSetting('createXmpIfMissing', checked)}
                />
              ),
            },
            {
              id: 'folder-image-counts',
              label: t('settings.general.folderImageCounts'),
              description: t('settings.general.folderImageCountsDesc'),
              control: (
                <SettingSwitch
                  checked={appSettings?.enableFolderImageCounts ?? false}
                  id="folder-image-counts-toggle"
                  label={t('settings.general.showImageCounts')}
                  onChange={(checked) => updateSetting('enableFolderImageCounts', checked)}
                />
              ),
            },
            appSettings?.enableFolderImageCounts && {
              id: 'always-show-folder-image-counts',
              label: t('settings.general.alwaysShowImageCounts'),
              description: t('settings.general.alwaysShowImageCountsDesc'),
              indent: true,
              control: (
                <SettingSwitch
                  checked={appSettings?.alwaysShowFolderImageCounts ?? false}
                  id="always-show-folder-image-counts-toggle"
                  label={t('settings.general.alwaysShowImageCounts')}
                  onChange={(checked) => updateSetting('alwaysShowFolderImageCounts', checked)}
                />
              ),
            },
            {
              id: 'hide-empty-folders',
              label: t('settings.general.hideEmptyFolders'),
              description: t('settings.general.hideEmptyFoldersDesc'),
              control: (
                <SettingSwitch
                  checked={appSettings?.hideEmptyFolders ?? false}
                  id="hide-empty-folders-toggle"
                  label={t('settings.general.hideEmptyFolders')}
                  onChange={(checked) => updateSetting('hideEmptyFolders', checked)}
                />
              ),
            },
            {
              id: 'prepare-folder-thumbnails',
              label: t('settings.general.prepareFolderThumbnails'),
              description: t('settings.general.prepareFolderThumbnailsDesc'),
              control: (
                <SettingSwitch
                  checked={appSettings?.prepareFolderThumbnails ?? true}
                  id="prepare-folder-thumbnails-toggle"
                  label={t('settings.general.prepareFolderThumbnails')}
                  onChange={(checked) => updateSetting('prepareFolderThumbnails', checked)}
                />
              ),
            },
            {
              id: 'import-on-card-connect',
              label: t('settings.general.importOnCardConnect'),
              description: t('settings.general.importOnCardConnectDesc'),
              control: (
                <SettingSwitch
                  checked={appSettings?.importOnCardConnect ?? true}
                  id="import-on-card-connect-toggle"
                  label={t('settings.general.importOnCardConnect')}
                  onChange={(checked) => updateSetting('importOnCardConnect', checked)}
                />
              ),
            },
            {
              id: 'display-edit-icon',
              label: t('settings.general.displayEditIcon'),
              description: t('settings.general.displayEditIconDesc'),
              control: (
                <SettingSwitch
                  checked={appSettings?.displayEditIcon ?? true}
                  id="display-edit-icon-toggle"
                  label={t('settings.general.displayEditIcon')}
                  onChange={(checked) => updateSetting('displayEditIcon', checked)}
                />
              ),
            },
            {
              id: 'auto-stack-created-images',
              label: t('settings.general.autoStackCreatedImages'),
              description: t('settings.general.autoStackCreatedImagesDesc'),
              control: (
                <SettingSwitch
                  checked={appSettings?.autoStackCreatedImages ?? true}
                  id="auto-stack-created-images-toggle"
                  label={t('settings.general.enableAutoStackCreatedImages')}
                  onChange={(checked) => updateSetting('autoStackCreatedImages', checked)}
                />
              ),
            },
            {
              id: 'expand-auto-created-stacks',
              label: t('settings.general.expandAutoCreatedStacks'),
              description: t('settings.general.expandAutoCreatedStacksDesc'),
              control: (
                <SettingSwitch
                  checked={appSettings?.expandAutoCreatedStacks ?? true}
                  id="expand-auto-created-stacks-toggle"
                  label={t('settings.general.enableExpandAutoCreatedStacks')}
                  onChange={(checked) => updateSetting('expandAutoCreatedStacks', checked)}
                />
              ),
            },
            {
              id: 'pair-acts-on-both',
              label: t('settings.general.pairActsOnBoth'),
              description: t('settings.general.pairActsOnBothDesc'),
              control: (
                <SettingSwitch
                  checked={appSettings?.pairActsOnBoth ?? true}
                  id="pair-acts-on-both-toggle"
                  label={t('settings.general.pairActsOnBoth')}
                  onChange={(checked) => updateSetting('pairActsOnBoth', checked)}
                />
              ),
            },
            {
              id: 'stack-top-rule',
              label: t('settings.general.stackTopRule'),
              description: t('settings.general.stackTopRuleDesc'),
              control: (
                <StackTopDropdown
                  className="w-full"
                  onChange={(rule) => updateSetting('stackTopRule', rule)}
                  value={appSettings?.stackTopRule ?? 'order'}
                />
              ),
            },
            {
              id: 'copy-name-suffix',
              label: t('settings.general.copyNameSuffix'),
              description: t('settings.general.copyNameSuffixDesc'),
              control: (
                <div className="flex items-center gap-3">
                  <SettingSwitch
                    checked={appSettings?.copyNameSuffixEnabled ?? false}
                    id="copy-name-suffix-toggle"
                    label={t('settings.general.enableCopyNameSuffix')}
                    onChange={(checked) => updateSetting('copyNameSuffixEnabled', checked)}
                  />
                  <Input
                    type="text"
                    value={appSettings?.copyNameSuffix ?? ''}
                    onChange={(event) => updateSetting('copyNameSuffix', event.target.value)}
                    placeholder={t('settings.general.copySuffixPlaceholder')}
                    className="max-w-48"
                    bgClassName="bg-bg-primary"
                  />
                </div>
              ),
            },
          ],
        },
      ]}
    />
  );
}

import { type RefObject, type PointerEvent as ReactPointerEvent } from 'react';
import { motion, AnimatePresence, LayoutGroup } from 'framer-motion';
import { useShallow } from 'zustand/react/shallow';
import clsx from 'clsx';

import Editor from '../panel/Editor';
import BottomBar from '../panel/BottomBar';
import RightPanelSwitcher from '../panel/right/RightPanelSwitcher';
import Resizer from '../ui/Resizer';
import Controls from '../panel/right/ControlsPanel';
import BlendPadPanel from '../panel/right/BlendPadPanel';
import ZoneTintPanel from '../panel/right/ZoneTintPanel';
import MetadataPanel from '../panel/right/MetadataPanel';
import CropPanel from '../panel/right/CropPanel';
import LensGeometryPanel from '../panel/right/LensGeometryPanel';
import TaggingPanel from '../panel/right/TaggingPanel';
import MasksPanel from '../panel/right/MasksPanel';
import AIPanel from '../panel/right/AIPanel';
import LooksPanel from '../panel/right/LooksPanel';
import HistoryPanel from '../panel/right/HistoryPanel';
import LookDialogHost from '../modals/LookDialogHost';
import ExportPanel from '../panel/right/ExportPanel';
import AutoSyncFooter from '../panel/right/AutoSyncFooter';
import DevelopLeftPanel from '../panel/DevelopLeftPanel';

import { type SnapshotSummary, useEditorStore } from '../../store/useEditorStore';
import { useUIStore } from '../../store/useUIStore';
import { useLibraryStore } from '../../store/useLibraryStore';
import { useProcessStore } from '../../store/useProcessStore';
import { useSettingsStore } from '../../store/useSettingsStore';

import { ImageFile, Orientation, Panel, ThumbnailAspectRatio } from '../ui/AppProperties';
import { GroupBadgeInfo } from '../../utils/imageGrouping';
import { ImageFlag } from '../../utils/imageFlags';

const panelVariants: any = {
  animate: (direction: number) => ({
    opacity: 1,
    y: 0,
    transition: { duration: direction === 0 ? 0 : 0.2, ease: 'circOut' },
  }),
  exit: (direction: number) => ({
    opacity: direction === 0 ? 1 : 0.2,
    y: direction === 0 ? 0 : direction > 0 ? -20 : 20,
    transition: { duration: direction === 0 ? 0 : 0.1, ease: 'circIn' },
  }),
  initial: (direction: number) => ({
    opacity: direction === 0 ? 1 : 0.2,
    y: direction === 0 ? 0 : direction > 0 ? 20 : -20,
  }),
};

interface EditorViewProps {
  transformWrapperRef: RefObject<any>;
  isResizing: boolean;
  isCompactPortrait: boolean;
  isAndroid: boolean;
  /** Looks and History show in the left panel, not as right panel tabs (Plan item 49; `UIState.hasDevelopLeftPanel`). */
  hasDevelopLeftPanel: boolean;
  compactEditorPanelHeight: number;
  compactEditorPanelCollapsedHeight: number;
  thumbnailAspectRatio: ThumbnailAspectRatio;
  sortedImageList: ImageFile[];
  groupBadgeInfo: Map<string, GroupBadgeInfo> | null;
  createResizeHandler: (stateKey: string, startSize: number) => (e: ReactPointerEvent<HTMLDivElement>) => void;
  createResizeResetHandler: (stateKey: string) => () => void;
  handleBackToLibrary: () => void;
  handleGoToPhoto: (path: string) => Promise<void>;
  handleEditorContextMenu: (...args: any) => void;
  createSnapshotCopy: (snapshot: SnapshotSummary) => void;
  handleThumbnailContextMenu: (...args: any) => void;
  handleImageClick: (...args: any) => void;
  handleLibraryRefresh: () => Promise<void>;
  handleClearSelection: () => void;
  handleCopyAdjustments: () => void;
  handlePasteAdjustments: () => void;
  handleResetEdit: () => void;
  handleRate: (...args: any) => void;
  handleSetFlag: (flag: ImageFlag) => void;
  handleSetColorLabel: (color: string | null, paths?: string[]) => Promise<void>;
  handleDeleteRejected: () => void;
  handleZoomChange: (zoom: number) => void;
  handleRightPanelSelect: (panelId: Panel) => void;
  requestThumbnails: any;
}

export default function EditorView({
  transformWrapperRef,
  isResizing,
  isCompactPortrait,
  isAndroid,
  hasDevelopLeftPanel,
  compactEditorPanelHeight,
  compactEditorPanelCollapsedHeight,
  thumbnailAspectRatio,
  sortedImageList,
  groupBadgeInfo,
  createResizeHandler,
  createResizeResetHandler,
  handleBackToLibrary,
  handleGoToPhoto,
  handleEditorContextMenu,
  createSnapshotCopy,
  handleThumbnailContextMenu,
  handleImageClick,
  handleLibraryRefresh,
  handleClearSelection,
  handleCopyAdjustments,
  handlePasteAdjustments,
  handleResetEdit,
  handleRate,
  handleSetFlag,
  handleSetColorLabel,
  handleDeleteRejected,
  handleZoomChange,
  handleRightPanelSelect,
  requestThumbnails,
}: EditorViewProps) {
  const { selectedImage } = useEditorStore(
    useShallow((state) => ({
      selectedImage: state.selectedImage,
    })),
  );

  const {
    isFullScreen,
    isInstantTransition,
    uiVisibility,
    bottomPanelHeight,
    rightPanelWidth,
    activeRightPanel,
    renderedRightPanel,
    slideDirection,
    setUI,
  } = useUIStore(
    useShallow((state) => ({
      isFullScreen: state.isFullScreen,
      isInstantTransition: state.isInstantTransition,
      uiVisibility: state.uiVisibility,
      bottomPanelHeight: state.bottomPanelHeight,
      rightPanelWidth: state.rightPanelWidth,
      activeRightPanel: state.activeRightPanel,
      renderedRightPanel: state.renderedRightPanel,
      slideDirection: state.slideDirection,
      setUI: state.setUI,
    })),
  );

  const { multiSelectedPaths, imageRatings, isViewLoading, rootPaths } = useLibraryStore(
    useShallow((state) => ({
      multiSelectedPaths: state.multiSelectedPaths,
      imageRatings: state.imageRatings,
      isViewLoading: state.isViewLoading,
      rootPaths: state.rootPaths,
    })),
  );

  const { exportState, isCopied, isPasted, setExportState } = useProcessStore(
    useShallow((state) => ({
      exportState: state.exportState,
      isCopied: state.isCopied,
      isPasted: state.isPasted,
      setExportState: state.setExportState,
    })),
  );

  const { appSettings, handleSettingsChange } = useSettingsStore(
    useShallow((state) => ({
      appSettings: state.appSettings,
      handleSettingsChange: state.handleSettingsChange,
    })),
  );

  const handleNavigateToCommunity = () => {
    handleBackToLibrary();
    setUI({ activeView: 'community' });
  };

  const editorNode = (
    <Editor
      onContextMenu={handleEditorContextMenu}
      onImageSelect={handleImageClick}
      transformWrapperRef={transformWrapperRef}
    />
  );

  const editorBottomBarComponent = (
    <BottomBar
      filmstripHeight={bottomPanelHeight}
      imageList={sortedImageList}
      imageRatings={imageRatings}
      groupBadgeInfo={groupBadgeInfo}
      isCopied={isCopied}
      isCopyDisabled={!selectedImage}
      isFilmstripVisible={uiVisibility.filmstrip}
      isLoading={isViewLoading}
      isPasted={isPasted}
      isPasteDisabled={useEditorStore.getState().copiedAdjustments === null}
      isRatingDisabled={!selectedImage}
      isResetDisabled={!selectedImage}
      isResizing={isResizing}
      multiSelectedPaths={multiSelectedPaths}
      onClearSelection={handleClearSelection}
      onContextMenu={handleThumbnailContextMenu}
      onCopy={handleCopyAdjustments}
      onDeleteRejected={handleDeleteRejected}
      onFlag={handleSetFlag}
      onSetColorLabel={handleSetColorLabel}
      onOpenCopyPasteSettings={() => setUI({ isCopyPasteSettingsModalOpen: true })}
      onImageSelect={handleImageClick}
      onLibraryRefresh={handleLibraryRefresh}
      onPaste={() => handlePasteAdjustments()}
      onRate={handleRate}
      onReset={handleResetEdit}
      onRequestThumbnails={requestThumbnails}
      onZoomChange={handleZoomChange}
      rating={imageRatings[selectedImage?.path || ''] || 0}
      selectedImage={selectedImage ?? undefined}
      setIsFilmstripVisible={(value: boolean) =>
        setUI((state) => ({ uiVisibility: { ...state.uiVisibility, filmstrip: value } }))
      }
      showFilmstrip={!isCompactPortrait}
      showZoomControls={!isAndroid}
      thumbnailAspectRatio={thumbnailAspectRatio}
      totalImages={sortedImageList.length}
    />
  );

  const editorBottomBarNode = (
    <div
      className={clsx(
        'flex flex-col w-full shrink-0',
        isFullScreen ? 'overflow-hidden' : 'relative z-30 overflow-visible',
        !isResizing && !isInstantTransition && 'transition-all duration-300 ease-in-out',
      )}
      style={{
        maxHeight: isFullScreen ? '0px' : '500px',
        opacity: isFullScreen ? 0 : 1,
      }}
    >
      {!isCompactPortrait && (
        <Resizer
          direction={Orientation.Horizontal}
          onMouseDown={createResizeHandler('bottom', bottomPanelHeight)}
          onDoubleClick={createResizeResetHandler('bottom')}
        />
      )}
      {editorBottomBarComponent}
    </div>
  );

  const editorRightPanelContent = (
    <LayoutGroup id="editor-right-panel">
      <AnimatePresence mode="wait" custom={slideDirection}>
        {activeRightPanel && (
          <motion.div
            animate="animate"
            className="h-full w-full"
            custom={slideDirection}
            exit="exit"
            initial="initial"
            key={renderedRightPanel}
            variants={panelVariants}
          >
            {renderedRightPanel === Panel.Adjustments && <Controls />}
            {renderedRightPanel === Panel.BlendPad && <BlendPadPanel />}
            {renderedRightPanel === Panel.ZoneTint && <ZoneTintPanel />}
            {renderedRightPanel === Panel.Metadata && <MetadataPanel onGoToPhoto={handleGoToPhoto} />}
            {renderedRightPanel === Panel.Crop && <CropPanel />}
            {renderedRightPanel === Panel.LensGeometry && <LensGeometryPanel />}
            {renderedRightPanel === Panel.Masks && <MasksPanel />}
            {renderedRightPanel === Panel.Presets && <LooksPanel onNavigateToCommunity={handleNavigateToCommunity} />}
            {renderedRightPanel === Panel.History && <HistoryPanel onCreateSnapshotCopy={createSnapshotCopy} />}
            {renderedRightPanel === Panel.Export && (
              <ExportPanel
                exportState={exportState}
                multiSelectedPaths={multiSelectedPaths}
                selectedImage={selectedImage}
                setExportState={setExportState}
                appSettings={appSettings}
                onSettingsChange={handleSettingsChange}
                rootPaths={rootPaths}
              />
            )}
            {renderedRightPanel === Panel.Ai && <AIPanel />}
            {renderedRightPanel === Panel.Tagging && <TaggingPanel />}
          </motion.div>
        )}
      </AnimatePresence>
    </LayoutGroup>
  );

  return (
    <div className={clsx('flex grow h-full min-h-0', isCompactPortrait ? 'flex-col gap-2' : 'flex-row')}>
      <LookDialogHost />
      {hasDevelopLeftPanel && (
        <DevelopLeftPanel
          createResizeHandler={createResizeHandler}
          createResizeResetHandler={createResizeResetHandler}
          isResizing={isResizing}
          onCreateSnapshotCopy={createSnapshotCopy}
          onNavigateToCommunity={handleNavigateToCommunity}
        />
      )}
      <div className={clsx('flex-1 flex flex-col min-w-0', isCompactPortrait && 'min-h-0')}>
        {editorNode}
        {!isCompactPortrait && editorBottomBarNode}
      </div>
      <div
        className={clsx(
          'compact-sidebar flex overflow-hidden shrink-0',
          isCompactPortrait ? 'flex-col bg-bg-secondary rounded-lg' : 'h-full bg-transparent',
          !isResizing && !isInstantTransition && 'transition-all duration-300 ease-in-out',
        )}
        style={
          isCompactPortrait
            ? {
                height: isFullScreen
                  ? '0px'
                  : `${activeRightPanel ? compactEditorPanelHeight : compactEditorPanelCollapsedHeight}px`,
                opacity: isFullScreen ? 0 : 1,
              }
            : {
                maxWidth: isFullScreen ? '0px' : '1000px',
                opacity: isFullScreen ? 0 : 1,
              }
        }
      >
        {isCompactPortrait ? (
          <>
            {activeRightPanel && !isFullScreen && (
              <Resizer
                direction={Orientation.Horizontal}
                onMouseDown={createResizeHandler('compact', compactEditorPanelHeight)}
                onDoubleClick={createResizeResetHandler('compact')}
              />
            )}
            <div className="min-h-0 flex-1 overflow-hidden">{editorRightPanelContent}</div>
            {activeRightPanel && <AutoSyncFooter />}
            <div className="shrink-0 border-t border-surface">
              <RightPanelSwitcher
                activePanel={activeRightPanel}
                onPanelSelect={handleRightPanelSelect}
                isInstantTransition={isInstantTransition}
                hasDevelopLeftPanel={hasDevelopLeftPanel}
              />
            </div>
            <div className="shrink-0 border-t border-surface">{editorBottomBarComponent}</div>
          </>
        ) : (
          <>
            <Resizer
              direction={Orientation.Vertical}
              onMouseDown={createResizeHandler('right', rightPanelWidth)}
              onDoubleClick={createResizeResetHandler('right')}
            />
            <div className="bg-bg-secondary rounded-lg h-full">
              <div
                className={clsx(
                  'h-full overflow-hidden',
                  !isResizing && !isInstantTransition && 'transition-all duration-300 ease-in-out',
                )}
                style={{ width: activeRightPanel ? `${rightPanelWidth}px` : '0px' }}
              >
                <div style={{ width: `${rightPanelWidth}px` }} className="h-full flex flex-col">
                  {/* `px-2 pt-2` matches the photo pane's `p-2` around its toolbar, so both rows line up. */}
                  <div className="shrink-0 px-2 pt-2 border-b border-surface">
                    {/* The tool bar keeps its tool open: a click on the highlighted one does nothing. */}
                    <RightPanelSwitcher
                      activePanel={activeRightPanel}
                      onPanelSelect={(panel) => panel !== activeRightPanel && handleRightPanelSelect(panel)}
                      isInstantTransition={isInstantTransition}
                      hasDevelopLeftPanel={hasDevelopLeftPanel}
                    />
                  </div>
                  <div className="min-h-0 flex-1">{editorRightPanelContent}</div>
                  <AutoSyncFooter />
                </div>
              </div>
            </div>
          </>
        )}
      </div>
    </div>
  );
}

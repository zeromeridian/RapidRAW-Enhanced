//! Cameras connected over PTP, through ImageCaptureCore as Image Capture reaches them.
//!
//! ImageCaptureCore's browser and cameras belong to the main thread: their delegate calls
//! arrive there, and the objects are kept there (`CAMERAS`). The commands run on worker threads
//! and hand each step to the main thread (`on_main`), waiting for its answer; requests that
//! answer later through a completion block (opening a session, a thumbnail, part of a file)
//! answer through a channel. A photo is imported by reading it in parts, so the app writes the
//! file itself and nothing on the camera is changed. macOS asks the user for no permission: ImageCaptureCore's authorization exists only
//! on iOS.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::sync::{Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use block2::RcBlock;
use chrono::{DateTime, Local, NaiveDateTime};
use image::DynamicImage;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_core_graphics::CGImage;
use objc2_foundation::{NSArray, NSData, NSDate, NSDictionary, NSError, NSNumber};
use objc2_image_capture_core::{
    ICCameraDevice, ICCameraDeviceDelegate, ICCameraFile, ICCameraItem, ICDevice, ICDeviceBrowser,
    ICDeviceBrowserDelegate, ICDeviceDelegate, ICDeviceLocationTypeMask, ICDeviceTypeMask,
    ICImageSourceThumbnailMaxPixelSize, ICTransportTypeMassStorage,
};
use rawler::Orientation;
use tauri::AppHandle;

use super::{ListedPhoto, camera_id, camera_of, photo_id};
use crate::focus_point::{READ_LIMIT, read_orientation};
use crate::formats::{is_heif_file, is_raw_file, is_supported_image_file};
use crate::image_processing::apply_orientation;
use crate::photo_import::ImportVolume;

/// How long a worker waits for the main thread to take one step.
const MAIN_THREAD_TIMEOUT: Duration = Duration::from_secs(10);
/// How long the browser may take, once started, to report the cameras already connected.
const FIRST_ENUMERATION_TIMEOUT: Duration = Duration::from_secs(3);
/// How long a camera may take to open a session and list its contents (thousands of photos).
const CATALOG_TIMEOUT: Duration = Duration::from_secs(180);
/// How long a camera may take for one thumbnail.
const THUMBNAIL_TIMEOUT: Duration = Duration::from_secs(30);
/// How long a camera may take to send a whole HEIF photo (a few MB), or one part of a download.
const FILE_READ_TIMEOUT: Duration = Duration::from_secs(60);
/// How much of a photo one read asks the camera for while the photo is downloaded.
const DOWNLOAD_CHUNK_BYTES: i64 = 16 * 1024 * 1024;
/// Reads of a download asked for at once: the next one waits at the camera while one is written.
const DOWNLOAD_PARTS_IN_FLIGHT: usize = 2;
/// HEIF previews are decoded at full size, so one at a time.
static HEIF_DECODE: Mutex<()> = Mutex::new(());
/// How often a worker looks again while it waits for the browser or a camera.
const POLL_INTERVAL: Duration = Duration::from_millis(150);

/// Apple's USB vendor id: the iPhones and iPads macOS lists as cameras.
const APPLE_USB_VENDOR_ID: i32 = 0x05AC;

/// Where a request's completion block sends its result.
type Answer<T> = mpsc::Receiver<Result<T, String>>;

/// A completion block that receives a file's data or an error.
type DataBlock = RcBlock<dyn Fn(*mut NSData, *mut NSError)>;

/// Where a `DataBlock` sends the data.
type DataAnswer = Answer<Vec<u8>>;

/// What the delegate learns from ImageCaptureCore; main thread only.
#[derive(Default)]
struct DelegateState {
    /// The browser has reported the cameras that were connected when it started.
    enumerated: Cell<bool>,
    /// Cameras (by id) that have listed their whole contents in their open session.
    ready: RefCell<HashSet<String>>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and `Drop` is not implemented.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "ThisIsRAWCameraImportDelegate"]
    #[ivars = DelegateState]
    struct CameraDelegate;

    unsafe impl NSObjectProtocol for CameraDelegate {}

    unsafe impl ICDeviceBrowserDelegate for CameraDelegate {
        #[unsafe(method(deviceBrowser:didAddDevice:moreComing:))]
        fn device_added(&self, _browser: &ICDeviceBrowser, _device: &ICDevice, _more_coming: bool) {
        }

        #[unsafe(method(deviceBrowser:didRemoveDevice:moreGoing:))]
        fn device_gone(&self, _browser: &ICDeviceBrowser, device: &ICDevice, _more_going: bool) {
            self.forget(device);
        }

        #[unsafe(method(deviceBrowserDidEnumerateLocalDevices:))]
        fn local_devices_enumerated(&self, _browser: &ICDeviceBrowser) {
            self.ivars().enumerated.set(true);
        }
    }

    unsafe impl ICDeviceDelegate for CameraDelegate {
        #[unsafe(method(device:didCloseSessionWithError:))]
        fn session_closed(&self, device: &ICDevice, _error: Option<&NSError>) {
            self.forget(device);
        }

        #[unsafe(method(didRemoveDevice:))]
        fn device_removed(&self, device: &ICDevice) {
            self.forget(device);
        }

        #[unsafe(method(device:didOpenSessionWithError:))]
        fn session_opened(&self, _device: &ICDevice, _error: Option<&NSError>) {}
    }

    // The camera delegate's required messages; only the finished catalog matters here.
    unsafe impl ICCameraDeviceDelegate for CameraDelegate {
        #[unsafe(method(cameraDevice:didAddItems:))]
        fn items_added(&self, _camera: &ICCameraDevice, _items: &NSArray<ICCameraItem>) {}

        #[unsafe(method(cameraDevice:didRemoveItems:))]
        fn items_removed(&self, _camera: &ICCameraDevice, _items: &NSArray<ICCameraItem>) {}

        #[unsafe(method(cameraDevice:didReceiveThumbnail:forItem:error:))]
        fn thumbnail_received(
            &self,
            _camera: &ICCameraDevice,
            _thumbnail: Option<&CGImage>,
            _item: &ICCameraItem,
            _error: Option<&NSError>,
        ) {
        }

        #[unsafe(method(cameraDevice:didReceiveMetadata:forItem:error:))]
        fn metadata_received(
            &self,
            _camera: &ICCameraDevice,
            _metadata: Option<&NSDictionary>,
            _item: &ICCameraItem,
            _error: Option<&NSError>,
        ) {
        }

        #[unsafe(method(cameraDevice:didRenameItems:))]
        fn items_renamed(&self, _camera: &ICCameraDevice, _items: &NSArray<ICCameraItem>) {}

        #[unsafe(method(cameraDeviceDidChangeCapability:))]
        fn capability_changed(&self, _camera: &ICCameraDevice) {}

        #[unsafe(method(cameraDevice:didReceivePTPEvent:))]
        fn ptp_event(&self, _camera: &ICCameraDevice, _event: &NSData) {}

        #[unsafe(method(deviceDidBecomeReadyWithCompleteContentCatalog:))]
        fn catalog_complete(&self, camera: &ICCameraDevice) {
            self.ivars().ready.borrow_mut().insert(device_id(camera));
        }

        #[unsafe(method(cameraDeviceDidRemoveAccessRestriction:))]
        fn access_restriction_removed(&self, _device: &ICDevice) {}

        #[unsafe(method(cameraDeviceDidEnableAccessRestriction:))]
        fn access_restriction_enabled(&self, _device: &ICDevice) {}
    }
);

impl CameraDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(DelegateState::default());
        // SAFETY: `NSObject`'s `init` on a freshly allocated object.
        unsafe { msg_send![super(this), init] }
    }

    /// A camera that was unplugged or lost its session must list its contents again.
    fn forget(&self, device: &ICDevice) {
        self.ivars().ready.borrow_mut().remove(&device_id(device));
    }
}

/// The browser and the photos of each camera's last listing; main thread only.
struct Cameras {
    browser: Retained<ICDeviceBrowser>,
    /// Kept alive here: the browser and cameras hold their delegate weakly.
    delegate: Retained<CameraDelegate>,
    /// Each camera's photos from its last listing, by camera id and photo id.
    files: RefCell<HashMap<String, HashMap<String, Retained<ICCameraFile>>>>,
    started: Instant,
}

thread_local! {
    static CAMERAS: OnceCell<Cameras> = const { OnceCell::new() };
}

impl Cameras {
    /// Starts looking for cameras on this Mac (not on the network).
    fn start(mtm: MainThreadMarker) -> Self {
        let delegate = CameraDelegate::new(mtm);
        // SAFETY: a new browser, set up on the main thread before it starts; the delegate is
        // kept alive in `Cameras` for as long as the browser.
        let browser = unsafe {
            let browser = ICDeviceBrowser::new();
            browser.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            browser.setBrowsedDeviceTypeMask(ICDeviceTypeMask(
                ICDeviceTypeMask::Camera.0 | ICDeviceLocationTypeMask::Local.0,
            ));
            browser.start();
            browser
        };
        Self {
            browser,
            delegate,
            files: RefCell::default(),
            started: Instant::now(),
        }
    }

    /// Whether the browser has reported the cameras that were connected when it started; after
    /// `FIRST_ENUMERATION_TIMEOUT` it counts as done even if macOS never said so.
    fn has_enumerated(&self) -> bool {
        self.delegate.ivars().enumerated.get()
            || self.started.elapsed() >= FIRST_ENUMERATION_TIMEOUT
    }

    /// The cameras connected over PTP, by id. Cameras that mount as a drive (mass storage) are
    /// left out: Import lists their `DCIM` folder as a drive. So are iPhones and iPads, which
    /// macOS also offers as cameras (owner 2026-12-18): Import is for cameras.
    fn connected(&self) -> Vec<(String, Retained<ICCameraDevice>)> {
        // SAFETY: the browser's device list, read on the main thread.
        let Some(devices) = (unsafe { self.browser.devices() }) else {
            return Vec::new();
        };
        devices
            .iter()
            .filter_map(|device| {
                let camera = device.downcast::<ICCameraDevice>().ok()?;
                // SAFETY: properties of a connected camera; the constant is ImageCaptureCore's.
                let (is_drive, is_apple) = unsafe {
                    (
                        camera
                            .transportType()
                            .is_some_and(|transport| *transport == *ICTransportTypeMassStorage),
                        camera.usbVendorID() == APPLE_USB_VENDOR_ID,
                    )
                };
                (!is_drive && !is_apple).then(|| (device_id(&camera), camera))
            })
            .collect()
    }

    fn camera(&self, id: &str) -> Result<Retained<ICCameraDevice>, String> {
        self.connected()
            .into_iter()
            .find_map(|(connected, camera)| (connected == id).then_some(camera))
            .ok_or_else(|| "The camera is no longer connected.".to_string())
    }
}

/// Runs `step` with the cameras on the main thread, starting the browser the first time.
fn with_cameras<T>(mtm: MainThreadMarker, step: impl FnOnce(&Cameras) -> T) -> T {
    CAMERAS.with(|cameras| step(cameras.get_or_init(|| Cameras::start(mtm))))
}

/// Runs `step` on the main thread and waits for its result. Must be called from a worker thread.
fn on_main<T: Send + 'static>(
    app_handle: &AppHandle,
    step: impl FnOnce(MainThreadMarker) -> T + Send + 'static,
) -> Result<T, String> {
    if MainThreadMarker::new().is_some() {
        return Err("Cameras are read from a worker thread, not the main thread.".to_string());
    }
    let (sender, receiver) = mpsc::sync_channel(1);
    app_handle
        .run_on_main_thread(move || {
            if let Some(mtm) = MainThreadMarker::new() {
                let _ = sender.send(step(mtm));
            }
        })
        .map_err(|error| error.to_string())?;
    receiver
        .recv_timeout(MAIN_THREAD_TIMEOUT)
        .map_err(|_| "The app did not answer while reading the camera.".to_string())
}

/// A camera's id: from its persistent id, which stays the same each time it is connected.
fn device_id(device: &ICDevice) -> String {
    // SAFETY: properties of a connected device, read on the main thread.
    let key = unsafe { device.persistentIDString().or_else(|| device.UUIDString()) };
    camera_id(&key.map_or_else(String::new, |key| key.to_string()))
}

fn error_text(error: *mut NSError) -> String {
    // SAFETY: ImageCaptureCore passes a valid error or null.
    unsafe { error.as_ref() }.map_or_else(
        || "The camera gave no answer.".to_string(),
        |error| error.localizedDescription().to_string(),
    )
}

/// The time `date` names, in this computer's time zone, as a camera's capture time is read.
fn local_time(date: &NSDate) -> Option<NaiveDateTime> {
    let seconds = date.timeIntervalSince1970();
    DateTime::from_timestamp(seconds.floor() as i64, 0)
        .map(|time| time.with_timezone(&Local).naive_local())
}

/// The folders and name of `item` on its camera, `/`-separated (`DCIM/100_FUJI/DSCF0001.RAF`).
fn item_path(item: &ICCameraItem, name: String) -> String {
    let mut parts = vec![name];
    // SAFETY: properties of the camera's items, read on the main thread.
    let mut folder = unsafe { item.parentFolder() };
    while let Some(current) = folder {
        // SAFETY: as above.
        unsafe {
            if let Some(name) = current.name() {
                parts.push(name.to_string());
            }
            folder = current.parentFolder();
        }
    }
    parts.reverse();
    parts.join("/")
}

pub(super) fn list_cameras(app_handle: &AppHandle) -> Result<Vec<ImportVolume>, String> {
    loop {
        let (enumerated, volumes) = on_main(app_handle, |mtm| {
            with_cameras(mtm, |cameras| {
                let connected = cameras.connected();
                cameras
                    .files
                    .borrow_mut()
                    .retain(|id, _| connected.iter().any(|(connected, _)| connected == id));
                let volumes = connected
                    .iter()
                    .map(|(id, camera)| {
                        // SAFETY: a property of a connected camera, read on the main thread.
                        let name = unsafe { camera.name() }
                            .map_or_else(|| "Camera".to_string(), |name| name.to_string());
                        ImportVolume {
                            name,
                            path: id.clone(),
                            is_camera: true,
                        }
                    })
                    .collect::<Vec<_>>();
                (cameras.has_enumerated(), volumes)
            })
        })?;
        // Right after the browser starts it has not reported the cameras connected yet.
        if enumerated {
            return Ok(volumes);
        }
        thread::sleep(POLL_INTERVAL);
    }
}

/// Opens a session on camera `id` unless one is open; the receiver answers once it is.
fn open_session(cameras: &Cameras, id: &str) -> Result<Option<Answer<()>>, String> {
    let camera = cameras.camera(id)?;
    // SAFETY: a connected camera, on the main thread; its delegate is kept alive in `Cameras`.
    unsafe {
        if camera.hasOpenSession() {
            return Ok(None);
        }
        camera.setDelegate(Some(ProtocolObject::from_ref(&*cameras.delegate)));
    }
    let (sender, receiver) = mpsc::sync_channel(1);
    let opened = RcBlock::new(move |error: *mut NSError| {
        let _ = sender.send(if error.is_null() {
            Ok(())
        } else {
            Err(error_text(error))
        });
    });
    // SAFETY: no options; the block owns everything it uses.
    unsafe { camera.requestOpenSessionWithOptions_completion(None, &opened) };
    Ok(Some(receiver))
}

/// The supported photos of camera `id` once it has listed its whole contents, else `None`;
/// remembers each photo's file for its thumbnail.
fn listed_photos(
    cameras: &Cameras,
    id: &str,
) -> Result<Option<Vec<(String, ListedPhoto)>>, String> {
    let camera = cameras.camera(id)?;
    let is_ready = cameras.delegate.ivars().ready.borrow().contains(id)
        // SAFETY: properties of a connected camera, read on the main thread.
        || unsafe { camera.hasOpenSession() && camera.contentCatalogPercentCompleted() >= 100 };
    if !is_ready {
        return Ok(None);
    }
    let mut photos = Vec::new();
    let mut files = HashMap::new();
    // SAFETY: the camera's files, read on the main thread.
    let items = unsafe { camera.mediaFiles() }.unwrap_or_default();
    for item in items.iter() {
        let Ok(file) = item.downcast::<ICCameraFile>() else {
            continue;
        };
        // SAFETY: properties of the camera's files, read on the main thread.
        let (name, date, size) = unsafe {
            (
                file.name(),
                file.exifCreationDate()
                    .or_else(|| file.creationDate())
                    .or_else(|| file.fileCreationDate()),
                file.fileSize(),
            )
        };
        let Some(name) = name.map(|name| name.to_string()) else {
            continue;
        };
        if !is_supported_image_file(Path::new(&name)) {
            continue;
        }
        let photo = photo_id(id, &item_path(&file, name));
        let capture_time = date
            .as_deref()
            .and_then(local_time)
            .unwrap_or_else(|| Local::now().naive_local());
        let size = u64::try_from(size).unwrap_or_default();
        photos.push((photo.clone(), ListedPhoto { capture_time, size }));
        files.insert(photo, file);
    }
    cameras.files.borrow_mut().insert(id.to_string(), files);
    Ok(Some(photos))
}

pub(super) fn list_photos(
    id: &str,
    is_current: &dyn Fn() -> bool,
    app_handle: &AppHandle,
) -> Result<Vec<(String, ListedPhoto)>, String> {
    let started = Instant::now();
    let camera = id.to_string();
    let opening = on_main(app_handle, move |mtm| {
        with_cameras(mtm, |cameras| open_session(cameras, &camera))
    })??;
    if let Some(opening) = opening {
        opening
            .recv_timeout(CATALOG_TIMEOUT)
            .map_err(|_| "The camera did not open in time.".to_string())??;
    }
    let deadline = started + CATALOG_TIMEOUT;
    loop {
        if !is_current() {
            return Ok(Vec::new());
        }
        let camera = id.to_string();
        let listed = on_main(app_handle, move |mtm| {
            with_cameras(mtm, |cameras| listed_photos(cameras, &camera))
        })??;
        if let Some(photos) = listed {
            log::info!(
                "[import] Camera {id}: {} photos listed in {} ms",
                photos.len(),
                started.elapsed().as_millis()
            );
            return Ok(photos);
        }
        if Instant::now() >= deadline {
            return Err("The camera took too long to list its photos.".to_string());
        }
        thread::sleep(POLL_INTERVAL);
    }
}

/// The camera file of photo `id`, from its camera's last listing.
fn listed_file(cameras: &Cameras, id: &str) -> Result<Retained<ICCameraFile>, String> {
    camera_of(id)
        .and_then(|camera| cameras.files.borrow().get(camera)?.get(id).cloned())
        .ok_or_else(|| "The photo is no longer on the camera's list.".to_string())
}

/// A completion block that sends the data it receives, or its error, to the answer.
fn data_answer() -> (DataBlock, DataAnswer) {
    let (sender, receiver) = mpsc::sync_channel(1);
    let block = RcBlock::new(move |data: *mut NSData, error: *mut NSError| {
        // SAFETY: ImageCaptureCore passes valid data or null.
        let _ = sender.send(match unsafe { data.as_ref() } {
            Some(data) => Ok(data.to_vec()),
            None => Err(error_text(error)),
        });
    });
    (block, receiver)
}

/// Asks the camera for a preview of photo `id`, its long side at most `max_size` pixels, and for
/// the start of the photo, whose EXIF orientation turns the preview upright: the camera sends
/// its previews unturned, and neither ImageCaptureCore's `orientation` nor the metadata it reads
/// gives the turn of a RAF (owner's X-M5, `2.7.1` and `2.7.2`).
fn request_preview(
    cameras: &Cameras,
    id: &str,
    max_size: u32,
) -> Result<(DataAnswer, DataAnswer), String> {
    let file = listed_file(cameras, id)?;
    let size = NSNumber::new_u32(max_size);
    // SAFETY: ImageCaptureCore's option key, with the number it expects.
    let options = unsafe {
        NSDictionary::<_, AnyObject>::from_slices(
            &[ICImageSourceThumbnailMaxPixelSize],
            &[size.as_ref()],
        )
    };
    let (preview_received, preview) = data_answer();
    // SAFETY: a file of a connected camera, on the main thread; the block owns what it uses.
    unsafe { file.requestThumbnailDataWithOptions_completion(Some(&options), &preview_received) };
    let start = read_file(&file, 0, READ_LIMIT as i64);
    Ok((preview, start))
}

/// Asks the camera for `length` bytes of `file` from `offset`, or up to its end if it is shorter.
fn read_file(file: &ICCameraFile, offset: i64, length: i64) -> DataAnswer {
    let (received, data) = data_answer();
    // SAFETY: a file of a connected camera, on the main thread; the block owns what it uses.
    unsafe {
        let length = length.min(file.fileSize() - offset);
        file.requestReadDataAtOffset_length_completion(offset, length, &received);
    }
    data
}

/// Asks the camera for the whole file of photo `id`.
fn request_file(cameras: &Cameras, id: &str) -> Result<DataAnswer, String> {
    let file = listed_file(cameras, id)?;
    // SAFETY: a property of a file of a connected camera, read on the main thread.
    let size = unsafe { file.fileSize() };
    Ok(read_file(&file, 0, size))
}

/// The moment `date` names, if it is after 1970.
fn system_time(date: &NSDate) -> Option<SystemTime> {
    UNIX_EPOCH.checked_add(Duration::try_from_secs_f64(date.timeIntervalSince1970()).ok()?)
}

/// The size and file date of photo `id`. Its camera must still be connected, so an unplugged
/// camera fails each photo at once instead of after a timeout.
fn file_facts(cameras: &Cameras, id: &str) -> Result<(i64, Option<SystemTime>), String> {
    cameras.camera(camera_of(id).ok_or_else(|| format!("Not a camera: {id}"))?)?;
    let file = listed_file(cameras, id)?;
    // SAFETY: properties of a file of a connected camera, read on the main thread.
    let (size, date) = unsafe {
        (
            file.fileSize(),
            file.fileModificationDate()
                .or_else(|| file.modificationDate()),
        )
    };
    Ok((size, date.as_deref().and_then(system_time)))
}

/// Asks the camera for `length` bytes of photo `id` from `offset`.
fn request_part(
    id: &str,
    offset: i64,
    length: i64,
    app_handle: &AppHandle,
) -> Result<DataAnswer, String> {
    let photo = id.to_string();
    on_main(app_handle, move |mtm| {
        with_cameras(mtm, |cameras| {
            listed_file(cameras, &photo).map(|file| read_file(&file, offset, length))
        })
    })?
}

/// Keeps `DOWNLOAD_PARTS_IN_FLIGHT` parts asked for, so the camera does not wait while a part is
/// written; each part is written at its own place, and a short one is asked for again from where
/// it ended.
pub(super) fn download(
    id: &str,
    to: &Path,
    is_cancelled: &dyn Fn() -> bool,
    app_handle: &AppHandle,
) -> Result<(), String> {
    let started = Instant::now();
    let photo = id.to_string();
    let (size, modified) = on_main(app_handle, move |mtm| {
        with_cameras(mtm, |cameras| file_facts(cameras, &photo))
    })??;
    let file = File::create(to).map_err(|error| error.to_string())?;
    let mut parts = VecDeque::new();
    let mut next = 0;
    loop {
        while parts.len() < DOWNLOAD_PARTS_IN_FLIGHT && next < size {
            let length = DOWNLOAD_CHUNK_BYTES.min(size - next);
            parts.push_back((next, length, request_part(id, next, length, app_handle)?));
            next += length;
        }
        let Some((offset, length, part)) = parts.pop_front() else {
            break;
        };
        if is_cancelled() {
            return Err("The import was cancelled.".to_string());
        }
        let bytes = part
            .recv_timeout(FILE_READ_TIMEOUT)
            .map_err(|_| "The camera did not send the photo in time.".to_string())??;
        if bytes.is_empty() {
            return Err("The camera stopped sending the photo.".to_string());
        }
        let received = bytes.len().min(length as usize);
        file.write_all_at(&bytes[..received], offset as u64)
            .map_err(|error| error.to_string())?;
        let (rest_offset, rest) = (offset + received as i64, length - received as i64);
        if rest > 0 {
            parts.push_front((
                rest_offset,
                rest,
                request_part(id, rest_offset, rest, app_handle)?,
            ));
        }
    }
    // After the last write, which would set the date to now. A card's photos keep theirs too.
    if let Some(modified) = modified
        && let Err(error) = file.set_modified(modified)
    {
        log::warn!(
            "[import] Could not set the file date of {}: {error}",
            to.display()
        );
    }
    log::info!(
        "[import] Camera download of {id}: {} KB in {} ms",
        size / 1024,
        started.elapsed().as_millis()
    );
    Ok(())
}

pub(super) fn thumbnail(
    id: &str,
    max_size: u32,
    app_handle: &AppHandle,
) -> Result<DynamicImage, String> {
    let preview = if is_heif_file(Path::new(id)) {
        // The RAW of the same shot has a small camera preview; a HEIF alone is read whole
        // (owner 2026-12-18: half the preview traffic for RAW+HEIF).
        raw_partner(id, app_handle).and_then(|raw| match raw {
            Some(raw) => camera_preview(&raw, max_size, app_handle),
            None => heif_preview(id, app_handle),
        })
    } else {
        camera_preview(id, max_size, app_handle)
    };
    if let Err(error) = &preview {
        log::warn!("[import] No camera preview of {id}: {error}");
    }
    preview
}

/// The RAW file of the same shot as photo `id` (same folder and name) in its camera's listing.
fn raw_partner(id: &str, app_handle: &AppHandle) -> Result<Option<String>, String> {
    let photo = id.to_string();
    on_main(app_handle, move |mtm| {
        with_cameras(mtm, |cameras| {
            let shot = Path::new(&photo).with_extension("");
            let files = cameras.files.borrow();
            files.get(camera_of(&photo)?)?.keys().find_map(|other| {
                let same_shot = Path::new(other)
                    .with_extension("")
                    .as_os_str()
                    .eq_ignore_ascii_case(shot.as_os_str());
                (same_shot && is_raw_file(other)).then(|| other.clone())
            })
        })
    })
}

/// The camera's own preview, turned upright by the photo's orientation.
fn camera_preview(id: &str, max_size: u32, app_handle: &AppHandle) -> Result<DynamicImage, String> {
    let started = Instant::now();
    let photo = id.to_string();
    let (preview, start) = on_main(app_handle, move |mtm| {
        with_cameras(mtm, |cameras| request_preview(cameras, &photo, max_size))
    })??;
    let bytes = preview
        .recv_timeout(THUMBNAIL_TIMEOUT)
        .map_err(|_| "The camera did not send a preview in time.".to_string())??;
    // A photo whose start cannot be read or has no EXIF is shown as the camera sent it.
    let orientation = match start.recv_timeout(THUMBNAIL_TIMEOUT) {
        Ok(Ok(start)) => read_orientation(&start).unwrap_or_else(|| {
            log::warn!("[import] No EXIF orientation in the start of {id}");
            1
        }),
        Ok(Err(error)) => {
            log::warn!("[import] Could not read the start of {id}: {error}");
            1
        }
        Err(_) => 1,
    };
    let image = image::load_from_memory(&bytes).map_err(|error| error.to_string())?;
    let image = apply_orientation(
        image,
        Orientation::from_u16(orientation).unwrap_or(Orientation::Normal),
    );
    // Phase 1 measures what the camera sends (`IMPORT_PLAN.md`, open point B).
    log::info!(
        "[import] Camera preview of {id}: {}x{} px, {} KB, orientation {orientation}, {} ms",
        image.width(),
        image.height(),
        bytes.len() / 1024,
        started.elapsed().as_millis()
    );
    Ok(image)
}

/// The camera sends no preview of a HEIF photo (owner's X-M5, `2.7.1`), so the file is read and
/// decoded like the Library's HEIF photos, its own transforms turning it upright; one at a time,
/// as a full decode is large.
fn heif_preview(id: &str, app_handle: &AppHandle) -> Result<DynamicImage, String> {
    let started = Instant::now();
    let photo = id.to_string();
    let data = on_main(app_handle, move |mtm| {
        with_cameras(mtm, |cameras| request_file(cameras, &photo))
    })??;
    let bytes = data
        .recv_timeout(FILE_READ_TIMEOUT)
        .map_err(|_| "The camera did not send the photo in time.".to_string())??;
    let read_ms = started.elapsed().as_millis();
    let image = {
        let _turn = HEIF_DECODE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        crate::heif::decode(&bytes)
            .map_err(|error| error.to_string())?
            .image
    };
    log::info!(
        "[import] Camera preview of {id}: HEIF file of {} KB read in {read_ms} ms, {}x{} px, \
         {} ms",
        bytes.len() / 1024,
        image.width(),
        image.height(),
        started.elapsed().as_millis()
    );
    Ok(image)
}

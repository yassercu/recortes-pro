/** Typed bridge to the Rust commands. Keep in sync with `src-tauri/src/settings.rs`. */
import { Channel, invoke } from "@tauri-apps/api/core";

export type ImageFormat = "png" | "jpg";
export type AudioMode = "none" | "system" | "microphone" | "both";

export interface Settings {
  hotkeyShowToolbar: string;
  hotkeyCaptureRegion: string;
  hotkeyCaptureWindow: string;
  hotkeyCaptureFullscreen: string;
  hotkeyToggleRecording: string;
  hotkeyStopRecording: string;
  saveFolder: string;
  filenameTemplate: string;
  imageFormat: ImageFormat;
  copyToClipboard: boolean;
  showThumbnail: boolean;
  playSound: boolean;
  autostart: boolean;
  /** Opt-in: Print Screen also captures a region (replaces the Windows shortcut). */
  replacePrintScreen: boolean;
  fullscreenAllMonitors: boolean;
  defaultAudioMode: AudioMode;
  fps: number;
  accentColor: string;
  firstRunDone: boolean;
}

export type ActionName =
  | "showToolbar"
  | "captureRegion"
  | "captureWindow"
  | "captureFullscreen"
  | "toggleRecording"
  | "stopRecording"
  | "openSettings";

export const getSettings = (): Promise<Settings> => invoke<Settings>("get_settings");

export const saveSettings = (settings: Settings): Promise<Settings> =>
  invoke<Settings>("save_settings", { settings });

/** Print Screen warning from the last hotkey registration, or null when it is active or unused. */
export const getPrintScreenWarning = (): Promise<string | null> =>
  invoke<string | null>("get_print_screen_warning");

export const runAction = (action: ActionName): Promise<void> => invoke<void>("run_action", { action });

export const hideToolbar = (): Promise<void> => invoke<void>("hide_toolbar_cmd");

export const toggleToolbar = (): Promise<void> => invoke<void>("toggle_toolbar_cmd");

export const quitApp = (): Promise<void> => invoke<void>("quit_app");

export const setCaptureDelay = (seconds: number): Promise<void> =>
  invoke<void>("set_capture_delay", { seconds });

/* --- Captures (batch 2) ------------------------------------------------- */

export type CaptureMode = "region" | "window" | "fullscreen" | "record";

/**
 * `both` saves (and copies when enabled), `copy`/`save` override the settings and
 * `handoff` only feeds a post action (editor/pin/OCR) without writing anything.
 */
export type CaptureIntent = "both" | "copy" | "save" | "handoff";

/** Physical pixels, virtual-desktop coordinates. */
export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface MonitorInfo {
  index: number;
  name: string;
  rect: Rect;
  scaleFactor: number;
  isPrimary: boolean;
}

export interface WindowInfo {
  id: number;
  title: string;
  appName: string;
  rect: Rect;
}

export interface OverlayInfo {
  mode: CaptureMode;
  index: number;
  monitor: MonitorInfo;
  frameWidth: number;
  frameHeight: number;
  monitors: MonitorInfo[];
  windows: WindowInfo[];
}

export interface CaptureRecord {
  /** Id in the Rust handoff store; used by the editor, pins and OCR. */
  id: number;
  path: string | null;
  width: number;
  height: number;
  createdAt: string;
  copied: boolean;
}

export interface OcrSummary {
  lines: number;
  characters: number;
  preview: string;
}

export const overlayReady = (index: number): Promise<void> =>
  invoke<void>("overlay_ready", { index });

export const getOverlayInfo = (index: number): Promise<OverlayInfo> =>
  invoke<OverlayInfo>("get_overlay_info", { index });

/** Raw PNG bytes (ArrayBuffer), not base64. */
export const getOverlayFrame = (index: number): Promise<ArrayBuffer> =>
  invoke<ArrayBuffer>("get_overlay_frame", { index });

/** What to do with the crop besides copying/saving it. */
export type PostAction = "edit" | "pin" | "ocr";

export const finishRegion = (
  index: number,
  rect: Rect,
  intent: CaptureIntent,
  post: PostAction | null = null,
): Promise<void> => invoke<void>("finish_region", { index, ...rect, intent, post });

/**
 * Finishes a region the overlay already flattened (shapes painted in).
 *
 * The PNG travels as the raw IPC body, so the metadata rides in headers — a raw body
 * cannot carry JSON arguments (same channel as `saveEdited`). The Rust command
 * `finish_region_edited` reads them back from `Request::headers`.
 */
export const finishRegionEdited = (
  index: number,
  png: Uint8Array,
  rect: Rect,
  intent: CaptureIntent,
  post: PostAction | null = null,
): Promise<void> => {
  const headers: Record<string, string> = {
    "x-index": String(index),
    "x-rect": `${rect.x},${rect.y},${rect.width},${rect.height}`,
    "x-intent": intent,
  };
  if (post !== null) {
    headers["x-post"] = post;
  }
  return invoke<void>("finish_region_edited", png, { headers });
};

export const finishWindow = (index: number, x: number, y: number): Promise<void> =>
  invoke<void>("finish_window", { index, x, y });

export const cancelRegion = (): Promise<void> => invoke<void>("cancel_region");

export const getLastCapture = (): Promise<CaptureRecord | null> =>
  invoke<CaptureRecord | null>("get_last_capture");

/** Raw PNG bytes of the last capture, empty when there is none. */
export const getThumbPreview = (): Promise<ArrayBuffer> => invoke<ArrayBuffer>("get_thumb_preview");

export const copyLastCapture = (): Promise<void> => invoke<void>("copy_last_capture");

export const openCaptureFolder = (): Promise<void> => invoke<void>("open_capture_folder");

export const copyText = (text: string): Promise<void> => invoke<void>("copy_text", { text });

/* --- Editor, pins and OCR (batch 3) ------------------------------------- */

/** Original capture as PNG bytes (ArrayBuffer). */
export const getCapturePng = (id: number): Promise<ArrayBuffer> =>
  invoke<ArrayBuffer>("get_capture_png", { id });

export const openEditor = (id: number): Promise<void> => invoke<void>("open_editor", { id });

/** Original file of a capture, or `null` when it was never written to disk. */
export const getCapturePath = (id: number): Promise<string | null> =>
  invoke<string | null>("get_capture_path", { id });

export const openPin = (id: number): Promise<void> => invoke<void>("open_pin", { id });

export const runOcr = (id: number): Promise<OcrSummary> => invoke<OcrSummary>("run_ocr", { id });

export const copyCapture = (id: number): Promise<void> => invoke<void>("copy_capture", { id });

export const saveCapture = (id: number): Promise<CaptureRecord> =>
  invoke<CaptureRecord>("save_capture", { id });

/** Registers a flattened editor image and returns its fresh capture id. */
export const registerEdited = (png: Uint8Array): Promise<number> =>
  invoke<number>("register_edited", png);

/** `replace` overwrites the capture's original file (only when it has one). */
export type SaveMode = "copy" | "save" | "saveAs" | "replace";

/** Hex-encodes a path so it survives the ASCII-only IPC header channel. */
export function encodePathHeader(path: string): string {
  const bytes = new TextEncoder().encode(path);
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

/**
 * Sends the flattened PNG as a raw IPC body. Metadata travels in headers because a raw
 * body cannot carry JSON arguments.
 */
export const saveEdited = (
  id: number,
  png: Uint8Array,
  mode: SaveMode,
  path: string | null = null,
): Promise<CaptureRecord> => {
  const headers: Record<string, string> = {
    "x-capture-id": String(id),
    "x-save-mode": mode,
  };
  if (path !== null) {
    headers["x-save-path"] = encodePathHeader(path);
  }
  return invoke<CaptureRecord>("save_edited", png, { headers });
};

/* --- Recording (batch 4) ------------------------------------------------ */

/** Mirrors `record::RecordingInfo`. */
export interface RecordingInfo {
  recording: boolean;
  paused: boolean;
  path: string | null;
  audio: AudioMode;
  fps: number;
  elapsedSeconds: number;
}

/** Payload pushed to the thumbnail window when a recording finishes. */
export interface VideoPayload {
  path: string;
  name: string;
}

export const finishRecordRegion = (
  index: number,
  rect: Rect,
  audio: AudioMode,
  fps: number,
): Promise<void> => invoke<void>("finish_record_region", { index, ...rect, audio, fps });

export const finishRecordWindow = (
  index: number,
  x: number,
  y: number,
  audio: AudioMode,
  fps: number,
): Promise<void> => invoke<void>("finish_record_window", { index, x, y, audio, fps });

export const finishRecordFullscreen = (
  index: number,
  audio: AudioMode,
  fps: number,
): Promise<void> => invoke<void>("finish_record_fullscreen", { index, audio, fps });

export const cancelRecordSelection = (): Promise<void> =>
  invoke<void>("cancel_record_selection");

export const getRecordingState = (): Promise<RecordingInfo> =>
  invoke<RecordingInfo>("get_recording_state");

export const pauseRecording = (): Promise<void> => invoke<void>("pause_recording");

export const resumeRecording = (): Promise<void> => invoke<void>("resume_recording");

export const stopRecording = (): Promise<void> => invoke<void>("stop_recording");

export const cancelRecording = (): Promise<void> => invoke<void>("cancel_recording");

export const playRecording = (path: string): Promise<void> =>
  invoke<void>("play_recording", { path });

export const revealRecording = (path: string): Promise<void> =>
  invoke<void>("reveal_recording", { path });

/* --- Dialogs ------------------------------------------------------------ */

/** Opens the «Acerca de guiño» dialog. */
export const openAbout = (): Promise<void> => invoke<void>("open_about_cmd");

/* --- Updates (GitHub Releases) ------------------------------------------ */

/** Mirrors `updater::UpdateCheck` (serde `tag = "state", content = "data"`). */
export type UpdateCheck =
  | { state: "upToDate"; data: { currentVersion: string } }
  | {
      state: "available";
      data: { currentVersion: string; version: string; notes: string | null };
    }
  | { state: "failed"; data: { currentVersion: string; message: string } };

/** Mirrors `updater::DownloadEvent`. */
export type DownloadEvent =
  | { event: "started"; data: { contentLength: number | null } }
  | { event: "progress"; data: { chunkLength: number } }
  | { event: "finished"; data: null };

export const checkUpdate = (): Promise<UpdateCheck> => invoke<UpdateCheck>("check_update");

/** Downloads and installs the pending update; on Windows the app exits while installing. */
export const installUpdate = (onEvent: (event: DownloadEvent) => void): Promise<void> => {
  const channel = new Channel<DownloadEvent>();
  channel.onmessage = onEvent;
  return invoke<void>("install_update", { onEvent: channel });
};

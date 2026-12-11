/** Typed bridge to the Rust commands. Keep in sync with `src-tauri/src/settings.rs`. */
import { invoke } from "@tauri-apps/api/core";

export type ImageFormat = "png" | "jpg";
export type AudioMode = "none" | "system" | "microphone" | "both";

export interface Settings {
  hotkeyShowToolbar: string;
  hotkeyCaptureRegion: string;
  hotkeyCaptureWindow: string;
  hotkeyCaptureFullscreen: string;
  hotkeyToggleRecording: string;
  saveFolder: string;
  filenameTemplate: string;
  imageFormat: ImageFormat;
  copyToClipboard: boolean;
  showThumbnail: boolean;
  playSound: boolean;
  autostart: boolean;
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
  | "openSettings";

export const getSettings = (): Promise<Settings> => invoke<Settings>("get_settings");

export const saveSettings = (settings: Settings): Promise<Settings> =>
  invoke<Settings>("save_settings", { settings });

export const runAction = (action: ActionName): Promise<void> => invoke<void>("run_action", { action });

export const hideToolbar = (): Promise<void> => invoke<void>("hide_toolbar_cmd");

export const toggleToolbar = (): Promise<void> => invoke<void>("toggle_toolbar_cmd");

export const quitApp = (): Promise<void> => invoke<void>("quit_app");

export const setCaptureDelay = (seconds: number): Promise<void> =>
  invoke<void>("set_capture_delay", { seconds });

/* --- Captures (batch 2) ------------------------------------------------- */

export type CaptureMode = "region" | "window" | "fullscreen";

/** `both` saves (and copies when enabled), `copy`/`save` override the settings. */
export type CaptureIntent = "both" | "copy" | "save";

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
  path: string | null;
  width: number;
  height: number;
  createdAt: string;
  copied: boolean;
}

export const overlayReady = (index: number): Promise<void> =>
  invoke<void>("overlay_ready", { index });

export const getOverlayInfo = (index: number): Promise<OverlayInfo> =>
  invoke<OverlayInfo>("get_overlay_info", { index });

/** Raw PNG bytes (ArrayBuffer), not base64. */
export const getOverlayFrame = (index: number): Promise<ArrayBuffer> =>
  invoke<ArrayBuffer>("get_overlay_frame", { index });

export const finishRegion = (
  index: number,
  rect: Rect,
  intent: CaptureIntent,
): Promise<void> => invoke<void>("finish_region", { index, ...rect, intent });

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

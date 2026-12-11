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

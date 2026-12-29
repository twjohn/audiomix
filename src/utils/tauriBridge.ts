import { invoke } from "@tauri-apps/api/core";
import { listen, UnlistenFn } from "@tauri-apps/api/event";
import {
  AppAudioSession,
  AudioDeviceList,
  AutoLevelerConfig,
  AutoRouteConfig,
  BusId,
  ChannelEnhancerConfig,
  ChannelId,
  ChimeConfig,
  ChimeKind,
  CompressorConfig,
  DenoiseConfig,
  DuckingConfig,
  EqBandConfig,
  ExtraHotkeyAction,
  FullBackupImportResult,
  GateConfig,
  HardwareMicStatus,
  LimiterConfig,
  MeterFrame,
  MicTestAction,
  MixerPreset,
  OsdConfig,
  PresetSummary,
  PushToConfig,
  SonarConfigSummary,
  SonarImportOptions,
  SonarPreview,
  SpatialConfig,
  TestSignalType,
  UpdateCheckResult,
} from "../types/mixer";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function defaultChannel(id: ChannelId) {
  const isMic = id === "mic";
  return {
    id,
    input_gain_db: 0,
    denoise: { enabled: isMic, strength: 0.85, engine: "deep_filter_net" as const },
    gate: {
      enabled: isMic,
      threshold_db: -42,
      attack_ms: 2,
      hold_ms: 50,
      release_ms: 140,
      range_db: -60,
    },
    eq_enabled: true,
    eq_bands: [
      { enabled: isMic, filter_type: "high_pass" as const, freq_hz: isMic ? 80 : 31.25, gain_db: 0, q: 0.707 },
      { enabled: true, filter_type: "low_shelf" as const, freq_hz: 62, gain_db: 0, q: 0.707 },
      { enabled: true, filter_type: "peaking" as const, freq_hz: 125, gain_db: 0, q: 0.707 },
      { enabled: true, filter_type: "peaking" as const, freq_hz: 250, gain_db: 0, q: 1.0 },
      { enabled: true, filter_type: "peaking" as const, freq_hz: 500, gain_db: 0, q: 1.0 },
      { enabled: true, filter_type: "peaking" as const, freq_hz: 1000, gain_db: 0, q: 1.0 },
      { enabled: true, filter_type: "peaking" as const, freq_hz: 2000, gain_db: 0, q: 1.2 },
      { enabled: true, filter_type: "peaking" as const, freq_hz: 4000, gain_db: 0, q: 1.2 },
      { enabled: true, filter_type: "peaking" as const, freq_hz: 8000, gain_db: 0, q: 0.707 },
      { enabled: true, filter_type: "high_shelf" as const, freq_hz: 16000, gain_db: 0, q: 0.707 },
    ],
    eq_ab_slot: "a" as const,
    eq_bands_alt: null,
    enhancer: {
      deesser_enabled: false,
      deesser_amount: 0.45,
      bass_boost_db: 0,
      stereo_width: 1.0,
    },
    spatial: {
      enabled: false,
      mode: "fps_wide_stage" as const,
      immersion: 0.55,
      distance: 0.35,
    },
    leveler: {
      enabled: false,
      target_db: -18,
      max_boost_db: 12,
    },
    compressor: {
      enabled: isMic,
      threshold_db: -18,
      ratio: 3.0,
      attack_ms: 8,
      release_ms: 120,
      makeup_db: 2,
    },
    limiter: { enabled: true, ceiling_db: -0.5, release_ms: 60 },
    personal_fader: 0.75,
    personal_mute: isMic,
    stream_fader: 0.75,
    stream_mute: false,
    pan: 0,
    solo: false,
    test_signal: "off" as const,
    input_device: null,
    output_device: null,
  };
}

export function fallbackPreset(): MixerPreset {
  return {
    schema_version: 2,
    name: "Studio Default",
    streamer_mode: true,
    link_output_devices: true,
    chatmix: 0,
    personal_master_fader: 0.75,
    personal_master_mute: false,
    stream_master_fader: 0.75,
    stream_master_mute: false,
    personal_output_device: null,
    stream_output_device: null,
    channels: [
      defaultChannel("game"),
      defaultChannel("chat"),
      defaultChannel("media"),
      defaultChannel("aux"),
      defaultChannel("mic"),
    ],
    app_routes: [],
    hidden_apps: [],
    show_test_gen: false,
    ducking: {
      enabled: false,
      trigger_chat: true,
      trigger_mic: true,
      target_media: true,
      target_game: false,
      threshold_db: -34,
      reduction_db: -10,
      release_ms: 650,
      min_trigger_ms: 150,
    },
    virtual_dsp_mode: false,
    native_virtual_speakers: false,
    channel_virtual_sinks: [null, null, null, null],
    overlay_hotkey: "Ctrl+Alt+M",
    app_trims: [],
    quick_output_a: null,
    quick_output_b: null,
    extra_hotkeys: {
      mic_mute: "",
      master_mute: "",
      chatmix_game: "",
      chatmix_chat: "",
      output_switch: "",
    },
    auto_route: {
      enabled: true,
      auto_games: true,
      auto_media: true,
      auto_chat: true,
    },
    auto_route_ignored: [],
    push_to: {
      mode: "off",
      key: "",
      release_delay_ms: 150,
    },
    osd: {
      enabled: true,
      position: "top_right",
      duration_ms: 1800,
    },
    chimes: {
      enabled: true,
      volume: 0.35,
      on_mic_mute: true,
      on_output_switch: true,
      on_profile_change: true,
    },
    mic_sidetone_gain: 0.75,
  };
}

export const mixerApi = {
  async getMixerState(): Promise<MixerPreset> {
    if (!isTauriRuntime()) return fallbackPreset();
    return invoke<MixerPreset>("get_mixer_state");
  },

  async listAudioDevices(): Promise<AudioDeviceList> {
    if (!isTauriRuntime()) {
      return {
        inputs: [],
        outputs: [],
        virtual_cables: [],
        native_virtual: {
          usbip_installed: false,
          usbip_path: null,
          is_elevated: false,
          downloaded_installer_path: null,
          audiomix_exe_path: null,
          releases_url: "https://github.com/vadimgrn/usbip-win2/releases/latest",
          server_running: false,
          server_port: 3240,
          attached_mask: [false, false, false, false],
          last_error: null,
        },
        engine_sample_rate: 48000,
        active_personal_output: "Browser Preview Mode",
        active_stream_output: null,
        stream_healthy: true,
      };
    }
    return invoke<AudioDeviceList>("list_audio_devices");
  },

  async listAppSessions(): Promise<AppAudioSession[]> {
    if (!isTauriRuntime()) return [];
    return invoke<AppAudioSession[]>("list_app_sessions");
  },

  async setAppRoute(
    processName: string,
    channel: ChannelId | null
  ): Promise<AppAudioSession[]> {
    if (!isTauriRuntime()) return [];
    return invoke<AppAudioSession[]>("set_app_route", {
      processName,
      channel,
    });
  },

  async setAutoRoute(config: AutoRouteConfig): Promise<MixerPreset> {
    if (!isTauriRuntime()) return { ...fallbackPreset(), auto_route: config };
    return invoke<MixerPreset>("set_auto_route", { config });
  },

  async clearAutoRouteIgnored(): Promise<MixerPreset> {
    if (!isTauriRuntime()) return fallbackPreset();
    return invoke<MixerPreset>("clear_auto_route_ignored");
  },

  setAppTrim(processName: string, volume: number, muted: boolean) {
    if (!isTauriRuntime()) return;
    void invoke("set_app_trim", {
      processName,
      volume,
      muted,
    });
  },

  setChannelInputGain(channel: ChannelId, db: number) {
    if (!isTauriRuntime()) return;
    void invoke("set_channel_input_gain", { channel, db });
  },

  setChannelFader(channel: ChannelId, bus: BusId, fader: number) {
    if (!isTauriRuntime()) return;
    void invoke("set_channel_fader", { channel, bus, fader });
  },

  setChannelMute(channel: ChannelId, bus: BusId, muted: boolean) {
    if (!isTauriRuntime()) return;
    void invoke("set_channel_mute", { channel, bus, muted });
  },

  async getMicHardwareStatus(): Promise<HardwareMicStatus> {
    if (!isTauriRuntime()) {
      return { device_name: "Microphone", muted: false, available: false };
    }
    return invoke<HardwareMicStatus>("get_mic_hardware_status");
  },

  async setMicHardwareMute(muted: boolean): Promise<HardwareMicStatus> {
    if (!isTauriRuntime()) {
      return { device_name: "Microphone", muted, available: false };
    }
    return invoke<HardwareMicStatus>("set_mic_hardware_mute", { muted });
  },

  setChannelPan(channel: ChannelId, pan: number) {
    if (!isTauriRuntime()) return;
    void invoke("set_channel_pan", { channel, pan });
  },

  setChannelSolo(channel: ChannelId, solo: boolean) {
    if (!isTauriRuntime()) return;
    void invoke("set_channel_solo", { channel, solo });
  },

  setMasterFader(bus: BusId, fader: number) {
    if (!isTauriRuntime()) return;
    void invoke("set_master_fader", { bus, fader });
  },

  setMasterMute(bus: BusId, muted: boolean) {
    if (!isTauriRuntime()) return;
    void invoke("set_master_mute", { bus, muted });
  },

  setChatMix(value: number) {
    if (!isTauriRuntime()) return;
    void invoke("set_chatmix", { value });
  },

  setStreamerMode(enabled: boolean) {
    if (!isTauriRuntime()) return;
    void invoke("set_streamer_mode", { enabled });
  },

  setEqEnabled(channel: ChannelId, enabled: boolean) {
    if (!isTauriRuntime()) return;
    void invoke("set_eq_enabled", { channel, enabled });
  },

  setEqBand(channel: ChannelId, bandIndex: number, config: EqBandConfig) {
    if (!isTauriRuntime()) return;
    void invoke("set_eq_band", { channel, bandIndex, config });
  },

  async setEqBands(
    channel: ChannelId,
    bands: EqBandConfig[]
  ): Promise<MixerPreset | null> {
    if (!isTauriRuntime()) return null;
    return invoke<MixerPreset>("set_eq_bands", { channel, bands });
  },

  async toggleEqAb(channel: ChannelId): Promise<MixerPreset | null> {
    if (!isTauriRuntime()) return null;
    return invoke<MixerPreset>("toggle_eq_ab", { channel });
  },

  setGate(channel: ChannelId, config: GateConfig) {
    if (!isTauriRuntime()) return;
    void invoke("set_gate", { channel, config });
  },

  setCompressor(channel: ChannelId, config: CompressorConfig) {
    if (!isTauriRuntime()) return;
    void invoke("set_compressor", { channel, config });
  },

  setLimiter(channel: ChannelId, config: LimiterConfig) {
    if (!isTauriRuntime()) return;
    void invoke("set_limiter", { channel, config });
  },

  setDenoise(channel: ChannelId, config: DenoiseConfig) {
    if (!isTauriRuntime()) return;
    void invoke("set_denoise", { channel, config });
  },

  setEnhancer(channel: ChannelId, config: ChannelEnhancerConfig) {
    if (!isTauriRuntime()) return;
    void invoke("set_enhancer", { channel, config });
  },

  setSpatial(channel: ChannelId, config: SpatialConfig) {
    if (!isTauriRuntime()) return;
    void invoke("set_spatial", { channel, config });
  },

  setLeveler(channel: ChannelId, config: AutoLevelerConfig) {
    if (!isTauriRuntime()) return;
    void invoke("set_leveler", { channel, config });
  },

  setMicSidetoneGain(gain: number) {
    if (!isTauriRuntime()) return;
    void invoke("set_mic_sidetone_gain", { gain });
  },

  controlMicTest(action: MicTestAction) {
    if (!isTauriRuntime()) return;
    void invoke("control_mic_test", { action });
  },

  async setChimeConfig(config: ChimeConfig): Promise<MixerPreset> {
    if (!isTauriRuntime()) return { ...fallbackPreset(), chimes: config };
    return invoke<MixerPreset>("set_chime_config", { config });
  },

  previewChime(kind: ChimeKind) {
    if (!isTauriRuntime()) return;
    void invoke("preview_chime", { kind });
  },

  async setOsdConfig(config: OsdConfig): Promise<MixerPreset> {
    if (!isTauriRuntime()) return { ...fallbackPreset(), osd: config };
    return invoke<MixerPreset>("set_osd_config", { config });
  },

  previewOsdToast() {
    if (!isTauriRuntime()) return;
    void invoke("preview_osd_toast");
  },

  async setDucking(config: DuckingConfig): Promise<MixerPreset> {
    if (!isTauriRuntime()) return fallbackPreset();
    return invoke<MixerPreset>("set_ducking", { config });
  },

  async setMiniMode(enabled: boolean, alwaysOnTop = true): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("set_mini_mode", { enabled, alwaysOnTop });
  },

  async dismissMiniOverlay(): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("dismiss_mini_overlay");
  },

  startOverlayDrag() {
    if (!isTauriRuntime()) return;
    void invoke("start_overlay_drag");
  },

  async setOverlayHotkey(hotkey: string): Promise<MixerPreset> {
    if (!isTauriRuntime()) return { ...fallbackPreset(), overlay_hotkey: hotkey };
    return invoke<MixerPreset>("set_overlay_hotkey", { hotkey });
  },

  async setExtraHotkey(
    action: ExtraHotkeyAction,
    hotkey: string
  ): Promise<MixerPreset> {
    if (!isTauriRuntime()) return fallbackPreset();
    return invoke<MixerPreset>("set_extra_hotkey", { action, hotkey });
  },

  async setPushTo(config: PushToConfig): Promise<MixerPreset> {
    if (!isTauriRuntime()) return { ...fallbackPreset(), push_to: config };
    return invoke<MixerPreset>("set_push_to", { config });
  },

  async setQuickOutputs(
    outputA: string | null,
    outputB: string | null
  ): Promise<MixerPreset> {
    if (!isTauriRuntime()) return fallbackPreset();
    return invoke<MixerPreset>("set_quick_outputs", { outputA, outputB });
  },

  async toggleQuickOutput(): Promise<MixerPreset> {
    if (!isTauriRuntime()) return fallbackPreset();
    return invoke<MixerPreset>("toggle_quick_output");
  },

  async setAlwaysOnTop(pinned: boolean): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("set_always_on_top", { pinned });
  },

  async exportFullBackup(frontendPrefs: Record<string, unknown>): Promise<string> {
    if (!isTauriRuntime()) {
      return JSON.stringify(
        { backup_schema_version: 1, active_session: fallbackPreset(), user_presets: [], frontend_prefs: frontendPrefs },
        null,
        2
      );
    }
    return invoke<string>("export_full_backup", { frontendPrefs });
  },

  async importFullBackup(json: string): Promise<FullBackupImportResult> {
    if (!isTauriRuntime()) {
      const parsed = JSON.parse(json);
      return {
        preset: parsed.active_session ?? fallbackPreset(),
        restored_presets_count: parsed.user_presets?.length ?? 0,
        frontend_prefs: parsed.frontend_prefs ?? {},
      };
    }
    return invoke<FullBackupImportResult>("import_full_backup", { json });
  },

  setTestSignal(channel: ChannelId, signal: TestSignalType) {
    if (!isTauriRuntime()) return;
    void invoke("set_test_signal", { channel, signal });
  },

  setSelectedChannel(channel: ChannelId) {
    if (!isTauriRuntime()) return;
    void invoke("set_selected_channel", { channel });
  },

  async setChannelInputDevice(
    channel: ChannelId,
    device: string | null
  ): Promise<AudioDeviceList> {
    if (!isTauriRuntime()) return this.listAudioDevices();
    return invoke<AudioDeviceList>("set_channel_input_device", {
      channel,
      device,
    });
  },

  async setChannelOutputDevice(
    channel: ChannelId,
    device: string | null
  ): Promise<MixerPreset> {
    if (!isTauriRuntime()) return fallbackPreset();
    return invoke<MixerPreset>("set_channel_output_device", {
      channel,
      device,
    });
  },

  async setLinkOutputDevices(enabled: boolean): Promise<MixerPreset> {
    if (!isTauriRuntime()) return fallbackPreset();
    return invoke<MixerPreset>("set_link_output_devices", { enabled });
  },

  async setOutputDevice(
    bus: BusId,
    device: string | null
  ): Promise<AudioDeviceList> {
    if (!isTauriRuntime()) return this.listAudioDevices();
    return invoke<AudioDeviceList>("set_output_device", { bus, device });
  },

  async listPresets(): Promise<PresetSummary[]> {
    if (!isTauriRuntime()) {
      return [{ name: "Studio Default", is_factory: true, schema_version: 1 }];
    }
    return invoke<PresetSummary[]>("list_presets");
  },

  async applyPreset(name: string): Promise<MixerPreset> {
    if (!isTauriRuntime()) return fallbackPreset();
    return invoke<MixerPreset>("apply_preset", { name });
  },

  async savePreset(name: string): Promise<PresetSummary> {
    if (!isTauriRuntime()) {
      return { name, is_factory: false, schema_version: 1 };
    }
    return invoke<PresetSummary>("save_preset", { name });
  },

  async deletePreset(name: string): Promise<MixerPreset> {
    if (!isTauriRuntime()) return fallbackPreset();
    return invoke<MixerPreset>("delete_preset", { name });
  },

  async exportPresetJson(): Promise<string> {
    if (!isTauriRuntime()) return JSON.stringify(fallbackPreset(), null, 2);
    return invoke<string>("export_preset_json");
  },

  async importPresetJson(json: string): Promise<MixerPreset> {
    if (!isTauriRuntime()) return JSON.parse(json) as MixerPreset;
    return invoke<MixerPreset>("import_preset_json", { json });
  },

  async previewSteelSeriesSonar(dbPath: string | null = null): Promise<SonarPreview> {
    if (!isTauriRuntime()) {
      throw new Error("SteelSeries GG import requires the desktop application.");
    }
    return invoke<SonarPreview>("preview_steelseries_sonar", { dbPath });
  },

  async importSteelSeriesSonar(options: SonarImportOptions): Promise<MixerPreset> {
    if (!isTauriRuntime()) return fallbackPreset();
    return invoke<MixerPreset>("import_steelseries_sonar", { options });
  },

  async listSonarChannelPresets(
    channel: ChannelId,
    dbPath: string | null = null
  ): Promise<SonarConfigSummary[]> {
    if (!isTauriRuntime()) return [];
    return invoke<SonarConfigSummary[]>("list_sonar_channel_presets", {
      channel,
      dbPath,
    });
  },

  async applySonarChannelPreset(
    channel: ChannelId,
    configId: string,
    dbPath: string | null = null
  ): Promise<MixerPreset> {
    if (!isTauriRuntime()) return fallbackPreset();
    return invoke<MixerPreset>("apply_sonar_channel_preset", {
      channel,
      configId,
      dbPath,
    });
  },

  async setAppHidden(processName: string, hidden: boolean): Promise<MixerPreset> {
    if (!isTauriRuntime()) return fallbackPreset();
    return invoke<MixerPreset>("set_app_hidden", { processName, hidden });
  },

  async setShowTestGen(show: boolean): Promise<MixerPreset> {
    if (!isTauriRuntime()) return fallbackPreset();
    return invoke<MixerPreset>("set_show_test_gen", { show });
  },

  async setVirtualDspMode(enabled: boolean): Promise<MixerPreset> {
    if (!isTauriRuntime()) return fallbackPreset();
    return invoke<MixerPreset>("set_virtual_dsp_mode", { enabled });
  },

  async setNativeVirtualSpeakers(enabled: boolean): Promise<MixerPreset> {
    if (!isTauriRuntime()) return fallbackPreset();
    return invoke<MixerPreset>("set_native_virtual_speakers", { enabled });
  },

  async openUsbipDownloadPage(): Promise<void> {
    if (!isTauriRuntime()) {
      window.open("https://github.com/vadimgrn/usbip-win2/releases/latest", "_blank");
      return;
    }
    return invoke("open_usbip_download_page");
  },

  async launchUsbipInstaller(): Promise<string> {
    if (!isTauriRuntime()) {
      throw new Error("Installer launch requires the desktop app.");
    }
    return invoke<string>("launch_usbip_installer");
  },

  async pickJsonFile(title: string): Promise<string | null> {
    if (!isTauriRuntime()) return null;
    return invoke<string | null>("pick_json_file", { title });
  },

  async saveExportFile(
    fileStem: string,
    extension: string,
    content: string
  ): Promise<string> {
    if (!isTauriRuntime()) {
      const blob = new Blob([content], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `${fileStem}.${extension}`;
      a.click();
      URL.revokeObjectURL(url);
      return `${fileStem}.${extension}`;
    }
    return invoke<string>("save_export_file", { fileStem, extension, content });
  },

  async revealInExplorer(path: string): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("reveal_in_explorer", { path });
  },

  async getAppVersion(): Promise<string> {
    if (!isTauriRuntime()) return "1.6.1";
    return invoke<string>("get_app_version");
  },

  async checkForUpdates(): Promise<UpdateCheckResult> {
    if (!isTauriRuntime()) {
      return {
        status: "up_to_date",
        current_version: "1.6.1",
        latest_version: "1.6.1",
        release_notes: null,
        download_url: null,
        asset_name: null,
        release_url: "https://github.com/twjohn/audiomix/releases",
        message: "Browser preview mode (v1.6.1)",
      };
    }
    return invoke<UpdateCheckResult>("check_for_updates");
  },

  async downloadAndRunUpdate(
    downloadUrl: string,
    fileName: string
  ): Promise<string> {
    if (!isTauriRuntime()) {
      throw new Error("Installer download requires the desktop app.");
    }
    return invoke<string>("download_and_run_update", {
      downloadUrl,
      fileName,
    });
  },

  async openReleasesPage(): Promise<void> {
    if (!isTauriRuntime()) {
      window.open("https://github.com/twjohn/audiomix/releases", "_blank");
      return;
    }
    return invoke("open_releases_page");
  },

  async getAutostartEnabled(): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    return invoke<boolean>("get_autostart_enabled");
  },

  async setAutostart(enabled: boolean): Promise<boolean> {
    if (!isTauriRuntime()) return enabled;
    return invoke<boolean>("set_autostart", { enabled });
  },

  async installBootTask(): Promise<boolean> {
    if (!isTauriRuntime()) return true;
    return invoke<boolean>("install_boot_task");
  },

  async uninstallAudioMix(
    keepData: boolean,
    removeUsbipDriver: boolean
  ): Promise<void> {
    if (!isTauriRuntime()) {
      throw new Error("Uninstall requires the installed desktop application.");
    }
    await invoke("uninstall_audiomix", { keepData, removeUsbipDriver });
  },

  async setHotkeyRecording(active: boolean): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke("set_hotkey_recording", { active });
  },

  async pollHotkeyCapture(allowSingleKeyAndMouse: boolean): Promise<string | null> {
    if (!isTauriRuntime()) return null;
    return invoke<string | null>("poll_hotkey_capture", { allowSingleKeyAndMouse });
  },

  async getMiniPinned(): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    return invoke<boolean>("get_mini_pinned");
  },

  async subscribeStateSync(
    cb: (preset: MixerPreset) => void
  ): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<MixerPreset>("mixer://state-sync", (e) => cb(e.payload));
  },

  async subscribeMeters(cb: (frame: MeterFrame) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<MeterFrame>("mixer://meters", (e) => cb(e.payload));
  },

  async subscribeDevicesChanged(cb: () => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen("mixer://devices-changed", () => cb());
  },

  async subscribeSessions(
    cb: (sessions: AppAudioSession[]) => void
  ): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<AppAudioSession[]>("mixer://sessions", (e) => cb(e.payload));
  },

  async subscribeMicHwStatus(
    cb: (status: HardwareMicStatus) => void
  ): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<HardwareMicStatus>("mixer://mic-hw-status", (e) =>
      cb(e.payload)
    );
  },

  async subscribePresetChanged(
    cb: (preset: MixerPreset) => void
  ): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<MixerPreset>("mixer://preset-changed", (e) => cb(e.payload));
  },

  async subscribeSpectrum(cb: (bins: number[]) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<number[]>("mixer://spectrum", (e) => cb(e.payload));
  },

  async subscribeMiniMode(
    cb: (payload: { enabled: boolean; pinned: boolean }) => void
  ): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<{ enabled: boolean; pinned: boolean }>("mixer://mini-mode", (e) =>
      cb(e.payload)
    );
  },

  async subscribeMasterSync(
    cb: (payload: { fader: number; mute: boolean }) => void
  ): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<{ fader: number; mute: boolean }>("mixer://master-sync", (e) =>
      cb(e.payload)
    );
  },

  async subscribeChatMixSync(cb: (value: number) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<number>("mixer://chatmix-sync", (e) => cb(e.payload));
  },

  async subscribeAutoRouted(cb: (summary: string[]) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<string[]>("mixer://auto-routed", (e) => cb(e.payload));
  },

  windowStartDrag() {
    if (!isTauriRuntime()) return;
    void invoke("window_start_drag");
  },

  windowMinimize() {
    if (!isTauriRuntime()) return;
    void invoke("window_minimize");
  },

  async windowToggleMaximize(): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    return invoke<boolean>("window_toggle_maximize");
  },

  async windowIsMaximized(): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    return invoke<boolean>("window_is_maximized");
  },

  windowClose() {
    if (!isTauriRuntime()) return;
    void invoke("window_close");
  },

  async subscribeWindowMaximized(cb: (maximized: boolean) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<boolean>("mixer://window-maximized", (e) => cb(e.payload));
  },
};

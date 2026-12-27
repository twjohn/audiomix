import React, { useCallback, useEffect, useRef, useState } from "react";
import { FolderOpen, Headphones, Radio, VolumeX, X } from "lucide-react";
import {
  AppAudioSession,
  AudioDeviceList,
  AutoLevelerConfig,
  AutoRouteConfig,
  BusId,
  CHANNEL_ORDER,
  ChannelEnhancerConfig,
  ChannelId,
  ChimeConfig,
  ChimeKind,
  CompressorConfig,
  DenoiseConfig,
  DuckingConfig,
  emptyMeterFrame,
  EqBandConfig,
  ExtraHotkeyAction,
  faderToDb,
  formatDb,
  formatLufs,
  GateConfig,
  HardwareMicStatus,
  LimiterConfig,
  MeterFrame,
  MicTestAction,
  MixerPreset,
  OsdConfig,
  PresetSummary,
  PushToConfig,
  SpatialConfig,
  TestSignalType,
} from "./types/mixer";
import { fallbackPreset, mixerApi } from "./utils/tauriBridge";
import {
  applyCustomColors,
  applyTheme,
  CustomColorConfig,
  loadCustomColors,
  loadSavedTheme,
  resolveChannelColor,
  THEMES,
  ThemeId,
} from "./themes";
import { TopBar } from "./components/TopBar";
import { ChannelStrip, DspToggleModule } from "./components/ChannelStrip";
import { MeterCanvas } from "./components/MeterCanvas";
import { ChatMixControl } from "./components/ChatMixControl";
import { DspPanel } from "./components/DspPanel";
import { AppRouterModal, SettingsTab } from "./components/AppRouterModal";
import { SonarImportModal } from "./components/SonarImportModal";
import { AppDropZone, DropTargetId } from "./components/AppDropZone";
import { MiniConsole } from "./components/MiniConsole";

/** Isolated low-frequency (4 Hz, paused when hidden) Master Short-Term LUFS readout. */
const MasterLufsBadge: React.FC<{ meterRef: React.MutableRefObject<MeterFrame> }> = ({
  meterRef,
}) => {
  const [lufs, setLufs] = useState(-96);
  useEffect(() => {
    const id = window.setInterval(() => {
      if (document.hidden) return;
      const next = Math.round(meterRef.current.master_lufs * 10) / 10;
      setLufs((prev) => (prev === next ? prev : next));
    }, 250);
    return () => window.clearInterval(id);
  }, [meterRef]);

  const color =
    lufs <= -69.5
      ? "var(--text-muted)"
      : lufs > -9
        ? "#f43f5e"
        : lufs > -12
          ? "#fbbf24"
          : lufs >= -20
            ? "#34d399"
            : "var(--text-secondary)";

  return (
    <span
      className="lufs-badge"
      style={{ color }}
      title="Master Short-Term Loudness (ITU-R BS.1770-4, 3s window · Streaming target: -14 LUFS)"
    >
      {formatLufs(lufs)}
    </span>
  );
};

export default function App() {
  const isOverlayWindow =
    typeof window !== "undefined" &&
    new URLSearchParams(window.location.search).get("view") === "overlay";
  const [preset, setPreset] = useState<MixerPreset>(fallbackPreset);
  const [presets, setPresets] = useState<PresetSummary[]>([]);
  const [devices, setDevices] = useState<AudioDeviceList>({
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
    active_personal_output: null,
    active_stream_output: null,
    stream_healthy: true,
  });
  const [sessions, setSessions] = useState<AppAudioSession[]>([]);
  const [micHwStatus, setMicHwStatus] = useState<HardwareMicStatus>({
    device_name: "Microphone",
    muted: false,
    available: false,
  });
  const [selectedChannel, setSelectedChannel] = useState<ChannelId>("game");
  const [routerOpen, setRouterOpen] = useState(false);
  const [routerTab, setRouterTab] = useState<SettingsTab>("apps");
  const [sonarImportOpen, setSonarImportOpen] = useState(false);
  const [autostartEnabled, setAutostartEnabled] = useState(false);
  const [appVersion, setAppVersion] = useState("1.5.16");
  const [theme, setTheme] = useState<ThemeId>(() => loadSavedTheme());
  const [customColors, setCustomColors] = useState<CustomColorConfig>(() =>
    loadCustomColors()
  );
  const [miniPinned, setMiniPinned] = useState(false);
  const dragCleanupRef = useRef<(() => void) | null>(null);
  const [compactFaders, setCompactFaders] = useState(() =>
    typeof window !== "undefined" ? window.innerHeight <= 800 : false
  );

  useEffect(() => {
    const mq = window.matchMedia("(max-height: 800px)");
    const sync = () => setCompactFaders(mq.matches);
    sync();
    mq.addEventListener("change", sync);
    return () => mq.removeEventListener("change", sync);
  }, []);
  const [dragState, setDragState] = useState<{
    session: AppAudioSession;
    x: number;
    y: number;
    overTarget: DropTargetId | null;
  } | null>(null);
  const [toast, setToast] = useState<{
    text: string;
    isError?: boolean;
    actionLabel?: string;
    onAction?: () => void;
  } | null>(null);

  // Mutable refs updated directly from Tauri events -> read by 60 FPS Canvas meters & EQ RTA
  const meterRef = useRef<MeterFrame>(emptyMeterFrame());
  const spectrumRef = useRef<number[]>(new Array(64).fill(-72));
  // Short-lived per-app trim guard so 40 Hz background session broadcasts never snap a dragged slider back
  const trimOverrideRef = useRef<
    Map<string, { volume: number; muted: boolean; until: number }>
  >(new Map());

  const applyTrimOverrides = useCallback((list: AppAudioSession[]) => {
    const map = trimOverrideRef.current;
    if (map.size === 0) return list;
    const now = performance.now();
    for (const [k, v] of map.entries()) {
      if (v.until <= now) map.delete(k);
    }
    if (map.size === 0) return list;
    return list.map((s) => {
      if (s.kind !== "playback") return s;
      const ov = map.get(s.process_name.toLowerCase());
      return ov ? { ...s, trim_volume: ov.volume, trim_muted: ov.muted } : s;
    });
  }, []);

  const showToast = useCallback(
    (
      text: string,
      isError = false,
      action?: { label: string; onClick: () => void }
    ) => {
      setToast({
        text,
        isError,
        actionLabel: action?.label,
        onAction: action?.onClick,
      });
      window.setTimeout(
        () => {
          setToast((prev) => (prev?.text === text ? null : prev));
        },
        action ? 7500 : 3200
      );
    },
    []
  );

  const refreshDevicesAndSessions = useCallback(async () => {
    try {
      const [devList, sessList, hwMic] = await Promise.all([
        mixerApi.listAudioDevices(),
        mixerApi.listAppSessions(),
        mixerApi.getMicHardwareStatus(),
      ]);
      setDevices(devList);
      setSessions(applyTrimOverrides(sessList));
      setMicHwStatus(hwMic);
    } catch (err) {
      showToast(`Failed to query audio devices: ${String(err)}`, true);
    }
  }, [applyTrimOverrides, showToast]);

  useEffect(() => {
    let cancelled = false;
    const unlisteners: (() => void)[] = [];
    const track = (p: Promise<() => void>) =>
      p.then((fn) => {
        if (cancelled) {
          fn();
        } else {
          unlisteners.push(fn);
        }
      });

    // Attach all Tauri event listeners IMMEDIATELY before slow device/session queries so
    // startup events like `mixer://mini-mode` are never dropped and StrictMode never leaks them.
    const listenerPromises: Promise<void>[] = [
      track(
        mixerApi.subscribeMeters((frame) => {
          meterRef.current = frame;
        })
      ),
      track(
        mixerApi.subscribeDevicesChanged(() => {
          if (cancelled) return;
          void refreshDevicesAndSessions();
          void mixerApi.getMixerState().then((s) => {
            if (!cancelled) setPreset(s);
          });
        })
      ),
      track(
        mixerApi.subscribeSessions((list) => {
          if (!cancelled) setSessions(applyTrimOverrides(list));
        })
      ),
      track(
        mixerApi.subscribeMicHwStatus((status) => {
          if (!cancelled) setMicHwStatus(status);
        })
      ),
      track(
        mixerApi.subscribePresetChanged((updated) => {
          if (cancelled) return;
          setPreset(updated);
          showToast(`Loaded preset "${updated.name}"`);
        })
      ),
      track(
        mixerApi.subscribeStateSync((updated) => {
          if (cancelled) return;
          setPreset(updated);
        })
      ),
      track(
        mixerApi.subscribeMiniMode((payload) => {
          if (cancelled || !isOverlayWindow) return;
          setMiniPinned(payload.pinned);
          if (payload.enabled) {
            void mixerApi.getMixerState().then((s) => {
              if (!cancelled) setPreset(s);
            });
            void refreshDevicesAndSessions();
          }
        })
      ),
      track(
        mixerApi.subscribeMasterSync((payload) => {
          if (cancelled) return;
          setPreset((prev) => ({
            ...prev,
            personal_master_fader: payload.fader,
            personal_master_mute: payload.mute,
          }));
        })
      ),
      track(
        mixerApi.subscribeChatMixSync((value) => {
          if (cancelled) return;
          setPreset((prev) => ({
            ...prev,
            chatmix: value,
          }));
        })
      ),
      track(
        mixerApi.subscribeAutoRouted((summary) => {
          if (cancelled) return;
          void mixerApi.getMixerState().then((s) => {
            if (!cancelled) setPreset(s);
          });
          if (summary.length > 0) {
            showToast(`Auto-routed ${summary.join(", ")}`);
          }
        })
      ),
    ];

    if (!isOverlayWindow) {
      listenerPromises.push(
        track(
          mixerApi.subscribeSpectrum((bins) => {
            spectrumRef.current = bins;
          })
        )
      );
    }

    (async () => {
      await Promise.all(listenerPromises);
      if (cancelled) return;

      const [initialState, presetList, bootEnabled, versionStr, pinnedNow] =
        await Promise.all([
          mixerApi.getMixerState(),
          mixerApi.listPresets(),
          mixerApi.getAutostartEnabled(),
          mixerApi.getAppVersion(),
          isOverlayWindow ? mixerApi.getMiniPinned() : Promise.resolve(false),
        ]);
      if (cancelled) return;
      setPreset(initialState);
      setPresets(presetList);
      setAutostartEnabled(bootEnabled);
      setAppVersion(versionStr);
      if (isOverlayWindow) {
        setMiniPinned(pinnedNow);
      }
      await refreshDevicesAndSessions();
    })();

    const onWindowFocus = () => {
      void mixerApi.getMixerState().then((s) => {
        if (!cancelled) setPreset(s);
      });
      void refreshDevicesAndSessions();
    };
    const onStorageSync = () => {
      const nextTheme = loadSavedTheme();
      const nextColors = loadCustomColors();
      setTheme(nextTheme);
      applyTheme(nextTheme);
      setCustomColors(nextColors);
      applyCustomColors(nextColors);
    };
    window.addEventListener("focus", onWindowFocus);
    window.addEventListener("storage", onStorageSync);

    return () => {
      cancelled = true;
      window.removeEventListener("focus", onWindowFocus);
      window.removeEventListener("storage", onStorageSync);
      for (const fn of unlisteners) {
        fn();
      }
      dragCleanupRef.current?.();
    };
  }, [applyTrimOverrides, isOverlayWindow, refreshDevicesAndSessions, showToast]);

  // Keep backend RT spectrum tap aligned with the Main Console's selected channel strip
  // (never let the overlay window hijack selected_channel back to "game" on mount).
  useEffect(() => {
    if (!isOverlayWindow) {
      mixerApi.setSelectedChannel(selectedChannel);
    }
  }, [selectedChannel, isOverlayWindow]);

  const updateChannelLocal = useCallback(
    (chId: ChannelId, patch: (c: MixerPreset["channels"][number]) => MixerPreset["channels"][number]) => {
      setPreset((prev) => ({
        ...prev,
        channels: prev.channels.map((c) => (c.id === chId ? patch(c) : c)),
      }));
    },
    []
  );

  const selectedIndex = Math.max(0, CHANNEL_ORDER.indexOf(selectedChannel));
  const activeChannel = preset.channels[selectedIndex] ?? preset.channels[0];

  const handleFaderChange = (ch: ChannelId, bus: BusId, fader: number) => {
    mixerApi.setChannelFader(ch, bus, fader);
    updateChannelLocal(ch, (c) =>
      bus === "personal" ? { ...c, personal_fader: fader } : { ...c, stream_fader: fader }
    );
  };

  const handleMuteToggle = (ch: ChannelId, bus: BusId, muted: boolean) => {
    mixerApi.setChannelMute(ch, bus, muted);
    updateChannelLocal(ch, (c) =>
      bus === "personal" ? { ...c, personal_mute: muted } : { ...c, stream_mute: muted }
    );
  };

  const handleMicHardwareMuteToggle = async (muted: boolean) => {
    setMicHwStatus((prev) => ({ ...prev, muted }));
    try {
      const updated = await mixerApi.setMicHardwareMute(muted);
      setMicHwStatus(updated);
      updateChannelLocal("mic", (c) => ({ ...c, stream_mute: updated.muted }));
      showToast(
        `${updated.device_name} ${updated.muted ? "muted" : "unmuted"}`
      );
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleSoloToggle = (ch: ChannelId, solo: boolean) => {
    mixerApi.setChannelSolo(ch, solo);
    updateChannelLocal(ch, (c) => ({ ...c, solo }));
  };

  const handlePanChange = (ch: ChannelId, pan: number) => {
    mixerApi.setChannelPan(ch, pan);
    updateChannelLocal(ch, (c) => ({ ...c, pan }));
  };

  const handleTestSignal = (ch: ChannelId, signal: TestSignalType) => {
    mixerApi.setTestSignal(ch, signal);
    updateChannelLocal(ch, (c) => ({ ...c, test_signal: signal }));
  };

  const handleMasterFader = (bus: BusId, fader: number) => {
    mixerApi.setMasterFader(bus, fader);
    setPreset((prev) =>
      bus === "personal"
        ? { ...prev, personal_master_fader: fader }
        : { ...prev, stream_master_fader: fader }
    );
  };

  const handleMasterMute = (bus: BusId, muted: boolean) => {
    mixerApi.setMasterMute(bus, muted);
    setPreset((prev) =>
      bus === "personal"
        ? { ...prev, personal_master_mute: muted }
        : { ...prev, stream_master_mute: muted }
    );
  };

  const handleChatMix = (value: number) => {
    mixerApi.setChatMix(value);
    setPreset((prev) => ({ ...prev, chatmix: value }));
  };

  const handleToggleStreamerMode = () => {
    const next = !preset.streamer_mode;
    mixerApi.setStreamerMode(next);
    setPreset((prev) => ({ ...prev, streamer_mode: next }));
  };

  const handleChangeTheme = (next: ThemeId) => {
    setTheme(next);
    applyTheme(next);
    applyCustomColors(customColors);
    const meta = THEMES.find((t) => t.id === next);
    if (meta) {
      showToast(`Theme switched to ${meta.name}`);
    }
  };

  const handleChangeCustomColors = (next: CustomColorConfig) => {
    setCustomColors(next);
    applyCustomColors(next);
  };

  const handleSetDucking = async (cfg: DuckingConfig) => {
    try {
      const updated = await mixerApi.setDucking(cfg);
      setPreset(updated);
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleToggleDucking = async () => {
    const cur = preset.ducking ?? {
      enabled: false,
      trigger_chat: true,
      trigger_mic: true,
      target_media: true,
      target_game: false,
      threshold_db: -34,
      reduction_db: -10,
      release_ms: 650,
      min_trigger_ms: 150,
    };
    const next = { ...cur, enabled: !cur.enabled };
    await handleSetDucking(next);
    showToast(
      next.enabled
        ? "Auto-Ducking (Voice Priority) enabled"
        : "Auto-Ducking disabled"
    );
  };

  const handleEnterMiniMode = async () => {
    try {
      setRouterOpen(false);
      setSonarImportOpen(false);
      await mixerApi.setMiniMode(true, true);
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleExitMiniMode = async () => {
    try {
      await mixerApi.setMiniMode(false, false);
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleToggleMiniPin = async () => {
    const next = !miniPinned;
    setMiniPinned(next);
    try {
      await mixerApi.setAlwaysOnTop(next);
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleExportFullBackup = async (): Promise<boolean> => {
    try {
      const json = await mixerApi.exportFullBackup({
        theme,
        custom_colors: customColors,
      });
      const stamp = new Date().toISOString().slice(0, 10);
      const savedPath = await mixerApi.saveExportFile(
        `audiomix-backup-${stamp}`,
        "json",
        json
      );
      const fileName = savedPath.split(/[\\/]/).pop() ?? savedPath;
      showToast(`Exported backup: ${fileName}`, false, {
        label: "Show in File Explorer",
        onClick: () => void mixerApi.revealInExplorer(savedPath),
      });
      return true;
    } catch (err) {
      showToast(String(err), true);
      return false;
    }
  };

  const handleUninstallAudioMix = async (
    keepData: boolean,
    removeUsbipDriver: boolean
  ) => {
    try {
      await mixerApi.uninstallAudioMix(keepData, removeUsbipDriver);
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleImportFullBackup = async (json: string) => {
    try {
      const res = await mixerApi.importFullBackup(json);
      setPreset(res.preset);
      setPresets(await mixerApi.listPresets());
      await refreshDevicesAndSessions();
      if (res.frontend_prefs?.theme) {
        const t = res.frontend_prefs.theme as ThemeId;
        if (THEMES.some((item) => item.id === t)) {
          setTheme(t);
          applyTheme(t);
        }
      }
      if (res.frontend_prefs?.custom_colors) {
        const cc: CustomColorConfig = {
          accent: res.frontend_prefs.custom_colors.accent ?? null,
          channels: res.frontend_prefs.custom_colors.channels ?? {},
        };
        setCustomColors(cc);
        applyCustomColors(cc);
      }
      showToast(
        `Restored backup (${res.restored_presets_count} user preset${
          res.restored_presets_count === 1 ? "" : "s"
        } + settings)`
      );
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleToggleAutostart = async () => {
    const next = !autostartEnabled;
    try {
      const actual = await mixerApi.setAutostart(next);
      setAutostartEnabled(actual);
      showToast(
        actual
          ? "AudioMix will start minimized in the tray on Windows boot"
          : "Disabled launch on Windows boot"
      );
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleInstallBootTask = async () => {
    try {
      const enabled = await mixerApi.installBootTask();
      setAutostartEnabled(enabled);
      showToast(
        "Installed elevated Windows Boot Task — AudioMix will auto-start cleanly with zero UAC prompts"
      );
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleInputGain = (db: number) => {
    mixerApi.setChannelInputGain(selectedChannel, db);
    updateChannelLocal(selectedChannel, (c) => ({ ...c, input_gain_db: db }));
  };

  const handleDenoise = (cfg: DenoiseConfig) => {
    mixerApi.setDenoise(selectedChannel, cfg);
    updateChannelLocal(selectedChannel, (c) => ({ ...c, denoise: cfg }));
  };

  const handleGate = (cfg: GateConfig) => {
    mixerApi.setGate(selectedChannel, cfg);
    updateChannelLocal(selectedChannel, (c) => ({ ...c, gate: cfg }));
  };

  const handleEqEnabled = (enabled: boolean) => {
    mixerApi.setEqEnabled(selectedChannel, enabled);
    updateChannelLocal(selectedChannel, (c) => ({ ...c, eq_enabled: enabled }));
  };

  const handleEqBand = (bandIdx: number, cfg: EqBandConfig) => {
    mixerApi.setEqBand(selectedChannel, bandIdx, cfg);
    updateChannelLocal(selectedChannel, (c) => {
      const eq_bands = [...c.eq_bands];
      eq_bands[bandIdx] = cfg;
      return { ...c, eq_bands };
    });
  };

  const handleApplyEqBands = (bands: EqBandConfig[]) => {
    const cloned = bands.map((b) => ({ ...b }));
    updateChannelLocal(selectedChannel, (c) => ({
      ...c,
      eq_bands: cloned,
    }));
    void mixerApi.setEqBands(selectedChannel, cloned).then((updated) => {
      if (updated) setPreset(updated);
    });
  };

  const handleToggleEqAb = () => {
    updateChannelLocal(selectedChannel, (c) => {
      const prevActive = c.eq_bands.map((b) => ({ ...b }));
      const nextActive = c.eq_bands_alt
        ? c.eq_bands_alt.map((b) => ({ ...b }))
        : prevActive.map((b) => ({ ...b, gain_db: 0 }));
      return {
        ...c,
        eq_ab_slot: (c.eq_ab_slot ?? "a") === "a" ? "b" : "a",
        eq_bands: nextActive,
        eq_bands_alt: prevActive,
      };
    });
    void mixerApi.toggleEqAb(selectedChannel).then((updated) => {
      if (updated) setPreset(updated);
    });
  };

  const handleCompressor = (cfg: CompressorConfig) => {
    mixerApi.setCompressor(selectedChannel, cfg);
    updateChannelLocal(selectedChannel, (c) => ({ ...c, compressor: cfg }));
  };

  const handleEnhancer = (cfg: ChannelEnhancerConfig) => {
    mixerApi.setEnhancer(selectedChannel, cfg);
    updateChannelLocal(selectedChannel, (c) => ({ ...c, enhancer: cfg }));
  };

  const handleSpatial = (cfg: SpatialConfig) => {
    mixerApi.setSpatial(selectedChannel, cfg);
    updateChannelLocal(selectedChannel, (c) => ({ ...c, spatial: cfg }));
  };

  const handleLeveler = (cfg: AutoLevelerConfig) => {
    mixerApi.setLeveler(selectedChannel, cfg);
    updateChannelLocal(selectedChannel, (c) => ({ ...c, leveler: cfg }));
  };

  const handleMicSidetoneGain = (gain: number) => {
    const clamped = Math.max(0, Math.min(1, gain));
    mixerApi.setMicSidetoneGain(clamped);
    setPreset((p) => ({ ...p, mic_sidetone_gain: clamped }));
  };

  const handleMicTestAction = (action: MicTestAction) => {
    mixerApi.controlMicTest(action);
  };

  const handleToggleChannelDspModule = (chId: ChannelId, mod: DspToggleModule) => {
    const ch = preset.channels.find((c) => c.id === chId);
    if (!ch) return;
    switch (mod) {
      case "denoise": {
        const next = { ...ch.denoise, enabled: !ch.denoise.enabled };
        mixerApi.setDenoise(chId, next);
        updateChannelLocal(chId, (c) => ({ ...c, denoise: next }));
        break;
      }
      case "gate": {
        const next = { ...ch.gate, enabled: !ch.gate.enabled };
        mixerApi.setGate(chId, next);
        updateChannelLocal(chId, (c) => ({ ...c, gate: next }));
        break;
      }
      case "eq": {
        const next = !ch.eq_enabled;
        mixerApi.setEqEnabled(chId, next);
        updateChannelLocal(chId, (c) => ({ ...c, eq_enabled: next }));
        break;
      }
      case "deesser": {
        const base = ch.enhancer ?? {
          deesser_enabled: false,
          deesser_amount: 0.45,
          bass_boost_db: 0,
          stereo_width: 1.0,
        };
        const next = { ...base, deesser_enabled: !base.deesser_enabled };
        mixerApi.setEnhancer(chId, next);
        updateChannelLocal(chId, (c) => ({ ...c, enhancer: next }));
        break;
      }
      case "spatial": {
        const base = ch.spatial ?? {
          enabled: false,
          mode: "fps_wide_stage" as const,
          immersion: 0.55,
          distance: 0.35,
        };
        const next = { ...base, enabled: !base.enabled };
        mixerApi.setSpatial(chId, next);
        updateChannelLocal(chId, (c) => ({ ...c, spatial: next }));
        break;
      }
      case "leveler": {
        const base = ch.leveler ?? {
          enabled: false,
          target_db: -18,
          max_boost_db: 12,
        };
        const next = { ...base, enabled: !base.enabled };
        mixerApi.setLeveler(chId, next);
        updateChannelLocal(chId, (c) => ({ ...c, leveler: next }));
        break;
      }
      case "compressor": {
        const next = { ...ch.compressor, enabled: !ch.compressor.enabled };
        mixerApi.setCompressor(chId, next);
        updateChannelLocal(chId, (c) => ({ ...c, compressor: next }));
        break;
      }
      case "limiter": {
        const next = { ...ch.limiter, enabled: !ch.limiter.enabled };
        mixerApi.setLimiter(chId, next);
        updateChannelLocal(chId, (c) => ({ ...c, limiter: next }));
        break;
      }
    }
  };

  const handleLimiter = (cfg: LimiterConfig) => {
    mixerApi.setLimiter(selectedChannel, cfg);
    updateChannelLocal(selectedChannel, (c) => ({ ...c, limiter: cfg }));
  };

  const handleApplyPreset = async (name: string) => {
    try {
      const loaded = await mixerApi.applyPreset(name);
      setPreset(loaded);
      showToast(`Loaded preset "${loaded.name}"`);
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleSavePreset = async (name: string) => {
    try {
      await mixerApi.savePreset(name);
      setPreset((prev) => ({ ...prev, name }));
      setPresets(await mixerApi.listPresets());
      showToast(`Saved preset "${name}"`);
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleDeletePreset = async (name: string) => {
    try {
      const updatedPreset = await mixerApi.deletePreset(name);
      setPreset(updatedPreset);
      const updated = await mixerApi.listPresets();
      setPresets(updated);
      showToast(`Deleted preset "${name}"`);
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleExportJson = async () => {
    try {
      const json = await mixerApi.exportPresetJson();
      const stem = preset.name.toLowerCase().replace(/\s+/g, "_");
      const savedPath = await mixerApi.saveExportFile(stem, "audiomix.json", json);
      const fileName = savedPath.split(/[\\/]/).pop() ?? savedPath;
      showToast(`Exported preset: ${fileName}`, false, {
        label: "Show in File Explorer",
        onClick: () => void mixerApi.revealInExplorer(savedPath),
      });
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleImportJson = async (json: string) => {
    try {
      const imported = await mixerApi.importPresetJson(json);
      setPreset(imported);
      showToast(`Imported preset "${imported.name}"`);
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleAssignApp = useCallback(
    async (processName: string, channel: ChannelId | null) => {
      // Optimistic local update for instant drag-and-drop feel
      setSessions((prev) =>
        prev.map((s) =>
          s.kind === "playback" &&
          s.process_name.toLowerCase() === processName.toLowerCase()
            ? { ...s, assigned_channel: channel }
            : s
        )
      );
      try {
        const updated = await mixerApi.setAppRoute(processName, channel);
        setSessions(updated);
        setPreset(await mixerApi.getMixerState());
      } catch (err) {
        showToast(String(err), true);
      }
    },
    [showToast]
  );

  // Pointer-based drag-and-drop controller (immune to Tauri WebView2 native file-drop interception)
  const handleStartAppDrag = useCallback(
    (session: AppAudioSession, e: React.PointerEvent) => {
      e.preventDefault();
      dragCleanupRef.current?.();
      setDragState({
        session,
        x: e.clientX,
        y: e.clientY,
        overTarget: null,
      });

      const findDropTarget = (x: number, y: number): DropTargetId | null => {
        const els = document.elementsFromPoint(x, y);
        for (const el of els) {
          const target = (el as HTMLElement).dataset?.dropTarget as
            | DropTargetId
            | undefined;
          if (target) return target;
        }
        return null;
      };

      const onMove = (ev: PointerEvent) => {
        const over = findDropTarget(ev.clientX, ev.clientY);
        setDragState({
          session,
          x: ev.clientX,
          y: ev.clientY,
          overTarget: over,
        });
      };

      const cleanup = () => {
        window.removeEventListener("pointermove", onMove);
        window.removeEventListener("pointerup", onUp);
        window.removeEventListener("pointercancel", onCancel);
        window.removeEventListener("blur", onCancel);
        if (dragCleanupRef.current === cleanup) {
          dragCleanupRef.current = null;
        }
      };

      const onCancel = () => {
        cleanup();
        setDragState(null);
      };

      const onUp = (ev: PointerEvent) => {
        cleanup();
        const over = findDropTarget(ev.clientX, ev.clientY);
        setDragState(null);
        if (over === "unassigned") {
          void handleAssignApp(session.process_name, null);
        } else if (over && over !== "mic") {
          void handleAssignApp(session.process_name, over);
        }
      };

      dragCleanupRef.current = cleanup;
      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointerup", onUp);
      window.addEventListener("pointercancel", onCancel);
      window.addEventListener("blur", onCancel);
    },
    [handleAssignApp]
  );

  const draggingKey = dragState
    ? `${dragState.session.process_name.toLowerCase()}-${dragState.session.kind}`
    : null;
  const hiddenAppSet = new Set(preset.hidden_apps.map((h) => h.toLowerCase()));
  const unassignedSessions = sessions.filter(
    (s) =>
      s.kind === "playback" &&
      s.assigned_channel === null &&
      !hiddenAppSet.has(s.process_name.toLowerCase())
  );

  const handleSetAppHidden = async (processName: string, hidden: boolean) => {
    try {
      const updated = await mixerApi.setAppHidden(processName, hidden);
      setPreset(updated);
      showToast(
        hidden
          ? `Hid ${processName} from Apps to be routed (restore in Apps & Devices)`
          : `Restored ${processName} to Apps to be routed`
      );
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleSetAutoRoute = async (cfg: AutoRouteConfig) => {
    try {
      const updated = await mixerApi.setAutoRoute(cfg);
      setPreset(updated);
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleClearAutoRouteIgnored = async () => {
    try {
      const updated = await mixerApi.clearAutoRouteIgnored();
      setPreset(updated);
      showToast("Reset manually unassigned apps for Smart Auto-Route");
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleToggleShowTestGen = async () => {
    const next = !preset.show_test_gen;
    try {
      const updated = await mixerApi.setShowTestGen(next);
      setPreset(updated);
      showToast(
        next
          ? "Showing Test Signal Generator on channel headers"
          : "Hidden Test Signal Generator from channel headers"
      );
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleToggleVirtualDspMode = async () => {
    const next = !(preset.virtual_dsp_mode && !preset.native_virtual_speakers);
    try {
      const updated = await mixerApi.setVirtualDspMode(next);
      setPreset(updated);
      await refreshDevicesAndSessions();
      showToast(
        next
          ? "External Virtual Cable DSP Mode enabled — live 10-band EQ active!"
          : "External Virtual Cable Mode disabled — restored direct physical output"
      );
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleToggleNativeVirtualSpeakers = async () => {
    const next = !preset.native_virtual_speakers;
    try {
      const updated = await mixerApi.setNativeVirtualSpeakers(next);
      setPreset(updated);
      await refreshDevicesAndSessions();
      showToast(
        next
          ? "AudioMix Native Virtual Speakers active — 4 independent live DSP channels ready!"
          : "Detached AudioMix Native Speakers and restored direct physical output"
      );
    } catch (err) {
      await refreshDevicesAndSessions();
      showToast(String(err), true);
    }
  };

  const handleOpenUsbipDownload = async () => {
    try {
      await mixerApi.openUsbipDownloadPage();
      showToast("Opened official usbip-win2 GitHub Releases page — download & run USBip-*-x64.exe");
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleSetAppTrim = useCallback(
    (processName: string, volume: number, muted: boolean) => {
      const clamped = Math.max(0, Math.min(1, volume));
      const key = processName.toLowerCase();
      trimOverrideRef.current.set(key, {
        volume: clamped,
        muted,
        until: performance.now() + 700,
      });
      setSessions((prev) =>
        prev.map((s) =>
          s.kind === "playback" && s.process_name.toLowerCase() === key
            ? { ...s, trim_volume: clamped, trim_muted: muted }
            : s
        )
      );
      mixerApi.setAppTrim(processName, clamped, muted);
    },
    []
  );

  const handleSetQuickOutputs = async (
    outputA: string | null,
    outputB: string | null
  ) => {
    try {
      const updated = await mixerApi.setQuickOutputs(outputA, outputB);
      setPreset(updated);
      showToast("Saved Quick Output A / B pair");
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleToggleQuickOutput = async () => {
    try {
      const updated = await mixerApi.toggleQuickOutput();
      setPreset(updated);
      setDevices(await mixerApi.listAudioDevices());
      showToast(
        `Switched output → ${updated.personal_output_device ?? "Default"}`
      );
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleSetExtraHotkey = async (
    action: ExtraHotkeyAction,
    hotkey: string
  ) => {
    try {
      const updated = await mixerApi.setExtraHotkey(action, hotkey);
      setPreset(updated);
      const labelMap: Record<ExtraHotkeyAction, string> = {
        mic_mute: "Mic Mute",
        master_mute: "Master Mute",
        chatmix_game: "ChatMix → Game",
        chatmix_chat: "ChatMix → Chat",
        output_switch: "Output Switch (A ↔ B)",
      };
      showToast(
        hotkey === "None" || hotkey === ""
          ? `Disabled ${labelMap[action]} shortcut`
          : `${labelMap[action]} shortcut set to ${hotkey}`
      );
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleSetPushTo = async (cfg: PushToConfig) => {
    try {
      const updated = await mixerApi.setPushTo(cfg);
      setPreset(updated);
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleSetChimeConfig = async (cfg: ChimeConfig) => {
    try {
      const updated = await mixerApi.setChimeConfig(cfg);
      setPreset(updated);
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handlePreviewChime = (kind: ChimeKind) => {
    mixerApi.previewChime(kind);
  };

  const handleSetOsdConfig = async (cfg: OsdConfig) => {
    try {
      const updated = await mixerApi.setOsdConfig(cfg);
      setPreset(updated);
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handlePreviewOsdToast = () => {
    mixerApi.previewOsdToast();
  };

  const handleSetOverlayHotkey = async (hotkey: string) => {
    try {
      const updated = await mixerApi.setOverlayHotkey(hotkey);
      setPreset(updated);
      showToast(
        hotkey === "None"
          ? "Disabled Quick-Mixer global shortcut"
          : `Quick-Mixer global shortcut set to ${hotkey}`
      );
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleDismissMiniOverlay = async () => {
    try {
      await mixerApi.dismissMiniOverlay();
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleLaunchUsbipInstaller = async () => {
    try {
      const path = await mixerApi.launchUsbipInstaller();
      const name = path.split(/[\\/]/).pop() ?? "USBip installer";
      showToast(`Launched ${name} — finish install (reboot if prompted), then click Refresh`);
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleSetOutputDevice = async (bus: BusId, device: string | null) => {
    try {
      const updated = await mixerApi.setOutputDevice(bus, device);
      setDevices(updated);
      setPreset(await mixerApi.getMixerState());
      showToast(`Updated ${bus} master output device`);
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleSetChannelInputDevice = async (
    channel: ChannelId,
    device: string | null
  ) => {
    try {
      const updated = await mixerApi.setChannelInputDevice(channel, device);
      setDevices(updated);
      setPreset(await mixerApi.getMixerState());
      if (channel === "mic") {
        setMicHwStatus(await mixerApi.getMicHardwareStatus());
      }
      showToast(`Updated ${channel.toUpperCase()} input device`);
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleSetChannelOutputDevice = async (
    channel: ChannelId,
    device: string | null
  ) => {
    try {
      const updatedPreset = await mixerApi.setChannelOutputDevice(channel, device);
      setPreset(updatedPreset);
      setDevices(await mixerApi.listAudioDevices());
      showToast(
        updatedPreset.link_output_devices
          ? `Linked playback outputs → ${device ?? "System Default"}`
          : `${channel.toUpperCase()} output → ${device ?? "System Default"}`
      );
    } catch (err) {
      showToast(String(err), true);
    }
  };

  const handleToggleLinkOutputs = async () => {
    const next = !preset.link_output_devices;
    try {
      const updatedPreset = await mixerApi.setLinkOutputDevices(next);
      setPreset(updatedPreset);
      setDevices(await mixerApi.listAudioDevices());
      showToast(
        next
          ? "Linked Game, Chat, Media & Aux output devices"
          : "Unlinked playback output devices (independent per channel)"
      );
    } catch (err) {
      showToast(String(err), true);
    }
  };

  if (isOverlayWindow) {
    return (
      <>
        <MiniConsole
          preset={preset}
          sessions={sessions}
          outputDevices={devices.outputs}
          micHwStatus={micHwStatus}
          customColors={customColors}
          pinned={miniPinned}
          meterRef={meterRef}
          onExitMiniMode={() => void handleExitMiniMode()}
          onDismissOverlay={() => void handleDismissMiniOverlay()}
          onStartDrag={() => mixerApi.startOverlayDrag()}
          onTogglePin={() => void handleToggleMiniPin()}
          onToggleMicMute={() => void handleMicHardwareMuteToggle(!micHwStatus.muted)}
          onToggleMasterMute={() =>
            handleMasterMute("personal", !preset.personal_master_mute)
          }
          onToggleDucking={() => void handleToggleDucking()}
          onMasterFader={(f) => handleMasterFader("personal", f)}
          onChatMix={handleChatMix}
          onChannelFader={(ch, f) => handleFaderChange(ch, "personal", f)}
          onChannelMute={(ch, m) => handleMuteToggle(ch, "personal", m)}
          onChannelSolo={(ch, s) => handleSoloToggle(ch, s)}
          onAssignApp={(proc, ch) => void handleAssignApp(proc, ch)}
          onOutputDeviceChange={(dev) => void handleSetOutputDevice("personal", dev)}
          onToggleQuickOutput={() => void handleToggleQuickOutput()}
        />
        {toast && (
          <div className={`toast-banner ${toast.isError ? "error" : ""}`}>
            {toast.text}
          </div>
        )}
      </>
    );
  }

  return (
    <div className="app-shell">
      <TopBar
        presetName={preset.name}
        presets={presets}
        streamerMode={preset.streamer_mode}
        duckingEnabled={preset.ducking?.enabled ?? false}
        activePersonalOutput={preset.personal_output_device}
        quickOutputA={preset.quick_output_a ?? null}
        quickOutputB={preset.quick_output_b ?? null}
        devices={devices}
        meterRef={meterRef}
        onToggleStreamerMode={handleToggleStreamerMode}
        onToggleDucking={() => void handleToggleDucking()}
        onToggleQuickOutput={() => void handleToggleQuickOutput()}
        onEnterMiniMode={() => void handleEnterMiniMode()}
        onOpenSettings={() => {
          void refreshDevicesAndSessions();
          setRouterTab("apps");
          setRouterOpen(true);
        }}
        onApplyPreset={handleApplyPreset}
        onSavePreset={handleSavePreset}
        onDeletePreset={handleDeletePreset}
        onExportJson={handleExportJson}
        onImportJson={handleImportJson}
      />

      <main className="workspace-body">
        {/* Top Row: 5 Virtual Mixer Strips + Master / ChatMix Bus */}
        <section className="mixer-deck">
          {preset.channels.map((ch, idx) => {
            const assignedSessions = sessions.filter(
              (s) => s.assigned_channel === ch.id
            );
            return (
              <ChannelStrip
                key={ch.id}
                channel={ch}
                channelIndex={idx}
                channelColor={resolveChannelColor(ch.id, customColors)}
                streamerMode={preset.streamer_mode}
                horizontalFaders={compactFaders}
                showTestGen={preset.show_test_gen}
                selected={selectedChannel === ch.id}
                assignedSessions={assignedSessions}
                isDraggingAny={dragState !== null}
                dropHoverTarget={dragState?.overTarget ?? null}
                draggingKey={draggingKey}
                micHwStatus={ch.id === "mic" ? micHwStatus : undefined}
                micSidetoneGain={
                  ch.id === "mic" ? (preset.mic_sidetone_gain ?? 0.75) : undefined
                }
                linkOutputDevices={preset.link_output_devices}
                hideVirtualOutputs={
                  preset.native_virtual_speakers || preset.virtual_dsp_mode
                }
                defaultOutputDevice={preset.personal_output_device}
                outputDevices={devices.outputs}
                inputDevices={devices.inputs}
                meterRef={meterRef}
                onSelect={() => setSelectedChannel(ch.id)}
                onFaderChange={(bus, fader) => handleFaderChange(ch.id, bus, fader)}
                onMuteToggle={(bus, muted) => handleMuteToggle(ch.id, bus, muted)}
                onMicHardwareMuteToggle={
                  ch.id === "mic"
                    ? (m) => void handleMicHardwareMuteToggle(m)
                    : undefined
                }
                onMicSidetoneGainChange={
                  ch.id === "mic" ? handleMicSidetoneGain : undefined
                }
                onMicTestAction={ch.id === "mic" ? handleMicTestAction : undefined}
                onToggleDspModule={(mod) => handleToggleChannelDspModule(ch.id, mod)}
                onSoloToggle={(solo) => handleSoloToggle(ch.id, solo)}
                onPanChange={(pan) => handlePanChange(ch.id, pan)}
                onTestSignalChange={(sig) => handleTestSignal(ch.id, sig)}
                onStartAppDrag={handleStartAppDrag}
                onUnassignApp={(proc) => void handleAssignApp(proc, null)}
                onOutputDeviceChange={(dev) =>
                  void handleSetChannelOutputDevice(ch.id, dev)
                }
                onInputDeviceChange={(dev) =>
                  void handleSetChannelInputDevice(ch.id, dev)
                }
                onToggleLinkOutputs={() => void handleToggleLinkOutputs()}
              />
            );
          })}

          {/* Master Bus + ChatMix */}
          <div className="master-strip">
            <div className="channel-header" style={{ cursor: "default" }}>
              <div className="channel-badge">
                <div
                  className="channel-accent-bar"
                  style={{
                    background: "linear-gradient(180deg, #38bdf8, #c084fc)",
                  }}
                />
                <div>
                  <div className="channel-name">MASTER BUS</div>
                  <div className="channel-sub">
                    {devices.active_personal_output
                      ? devices.active_personal_output.slice(0, 22)
                      : "Default Output"}
                  </div>
                </div>
              </div>
              <MasterLufsBadge meterRef={meterRef} />
            </div>

            <ChatMixControl value={preset.chatmix} onChange={handleChatMix} />

            {compactFaders ? (
              <div className="strip-fader-area horizontal">
                <div className="h-fader-block">
                  <div className="h-fader-head">
                    <span className="fader-bus-tag personal">PERSONAL</span>
                    <span className="h-fader-readout">
                      {formatDb(faderToDb(preset.personal_master_fader))}
                    </span>
                  </div>
                  <div className="horizontal-fader-wrap">
                    <div className="h-fader-track-bg" />
                    <div className="h-fader-unity-mark" title="0 dB Unity" />
                    <input
                      type="range"
                      min={0}
                      max={1}
                      step={0.005}
                      value={preset.personal_master_fader}
                      onChange={(e) =>
                        handleMasterFader("personal", parseFloat(e.target.value))
                      }
                      onWheel={(e) => {
                        e.preventDefault();
                        const delta = e.deltaY < 0 ? 0.025 : -0.025;
                        const next = Math.max(
                          0,
                          Math.min(
                            1,
                            Math.round((preset.personal_master_fader + delta) * 200) / 200
                          )
                        );
                        handleMasterFader("personal", next);
                      }}
                      onDoubleClick={() => handleMasterFader("personal", 0.75)}
                      className="horizontal-fader"
                      title="Scroll to fine-tune · Double-click to reset to 0.0 dB"
                    />
                  </div>
                </div>

                <div className="h-meter-row">
                  <span className="fader-bus-tag personal">VU-P</span>
                  <MeterCanvas
                    meterRef={meterRef}
                    selector={(f) => f.personal_master}
                    orientation="horizontal"
                    height={16}
                    accentColor="#38bdf8"
                  />
                </div>

                {preset.streamer_mode && (
                  <>
                    <div className="h-fader-block">
                      <div className="h-fader-head">
                        <span className="fader-bus-tag stream">STREAM</span>
                        <span className="h-fader-readout">
                          {formatDb(faderToDb(preset.stream_master_fader))}
                        </span>
                      </div>
                      <div className="horizontal-fader-wrap">
                        <div className="h-fader-track-bg" />
                        <div className="h-fader-unity-mark" title="0 dB Unity" />
                        <input
                          type="range"
                          min={0}
                          max={1}
                          step={0.005}
                          value={preset.stream_master_fader}
                          onChange={(e) =>
                            handleMasterFader("stream", parseFloat(e.target.value))
                          }
                          onWheel={(e) => {
                            e.preventDefault();
                            const delta = e.deltaY < 0 ? 0.025 : -0.025;
                            const next = Math.max(
                              0,
                              Math.min(
                                1,
                                Math.round((preset.stream_master_fader + delta) * 200) / 200
                              )
                            );
                            handleMasterFader("stream", next);
                          }}
                          onDoubleClick={() => handleMasterFader("stream", 0.75)}
                          className="horizontal-fader stream-fader"
                          title="Scroll to fine-tune · Double-click to reset to 0.0 dB"
                        />
                      </div>
                    </div>
                    <div className="h-meter-row">
                      <span className="fader-bus-tag stream">VU-S</span>
                      <MeterCanvas
                        meterRef={meterRef}
                        selector={(f) => f.stream_master}
                        orientation="horizontal"
                        height={14}
                        accentColor="#c084fc"
                      />
                    </div>
                  </>
                )}
              </div>
            ) : (
              <div className="strip-fader-area">
                {/* Personal Master */}
                <div className="fader-column">
                  <span className="fader-bus-tag personal">PERSONAL</span>
                  <div className="vertical-fader-wrap">
                    <div className="fader-track-bg" />
                    <div className="fader-unity-mark" />
                    <input
                      type="range"
                      min={0}
                      max={1}
                      step={0.005}
                      value={preset.personal_master_fader}
                      onChange={(e) =>
                        handleMasterFader("personal", parseFloat(e.target.value))
                      }
                      onWheel={(e) => {
                        e.preventDefault();
                        const delta = e.deltaY < 0 ? 0.025 : -0.025;
                        const next = Math.max(
                          0,
                          Math.min(
                            1,
                            Math.round((preset.personal_master_fader + delta) * 200) / 200
                          )
                        );
                        handleMasterFader("personal", next);
                      }}
                      onDoubleClick={() => handleMasterFader("personal", 0.75)}
                      className="vertical-fader"
                      title="Scroll to fine-tune · Double-click to reset to 0.0 dB"
                    />
                  </div>
                  <span className="fader-readout">
                    {formatDb(faderToDb(preset.personal_master_fader))}
                  </span>
                </div>

                <div className="meter-column">
                  <span className="fader-bus-tag personal">VU-P</span>
                  <MeterCanvas
                    meterRef={meterRef}
                    selector={(f) => f.personal_master}
                    width={24}
                    accentColor="#38bdf8"
                  />
                  <span className="fader-readout" style={{ opacity: 0.45 }}>
                    L/R
                  </span>
                </div>

                {preset.streamer_mode && (
                  <>
                    <div className="meter-column">
                      <span className="fader-bus-tag stream">VU-S</span>
                      <MeterCanvas
                        meterRef={meterRef}
                        selector={(f) => f.stream_master}
                        width={22}
                        accentColor="#c084fc"
                      />
                      <span className="fader-readout" style={{ opacity: 0.45 }}>
                        L/R
                      </span>
                    </div>
                    <div className="fader-column">
                      <span className="fader-bus-tag stream">STREAM</span>
                      <div className="vertical-fader-wrap">
                        <div className="fader-track-bg" />
                        <div className="fader-unity-mark" />
                        <input
                          type="range"
                          min={0}
                          max={1}
                          step={0.005}
                          value={preset.stream_master_fader}
                          onChange={(e) =>
                            handleMasterFader("stream", parseFloat(e.target.value))
                          }
                          onWheel={(e) => {
                            e.preventDefault();
                            const delta = e.deltaY < 0 ? 0.025 : -0.025;
                            const next = Math.max(
                              0,
                              Math.min(
                                1,
                                Math.round((preset.stream_master_fader + delta) * 200) / 200
                              )
                            );
                            handleMasterFader("stream", next);
                          }}
                          onDoubleClick={() => handleMasterFader("stream", 0.75)}
                          className="vertical-fader stream-fader"
                          title="Scroll to fine-tune · Double-click to reset to 0.0 dB"
                        />
                      </div>
                      <span className="fader-readout">
                        {formatDb(faderToDb(preset.stream_master_fader))}
                      </span>
                    </div>
                  </>
                )}
              </div>
            )}

            <div className="strip-actions">
              <button
                className={`led-btn ${preset.personal_master_mute ? "muted" : ""}`}
                onClick={() =>
                  handleMasterMute("personal", !preset.personal_master_mute)
                }
              >
                {preset.personal_master_mute ? (
                  <VolumeX size={11} />
                ) : (
                  <Headphones size={11} />
                )}
                P-MUTE
              </button>
              <button
                className={`led-btn ${preset.stream_master_mute ? "muted" : ""}`}
                onClick={() =>
                  handleMasterMute("stream", !preset.stream_master_mute)
                }
                disabled={!preset.streamer_mode}
                style={{ opacity: preset.streamer_mode ? 1 : 0.4 }}
              >
                {preset.stream_master_mute ? (
                  <VolumeX size={11} />
                ) : (
                  <Radio size={11} />
                )}
                S-MUTE
              </button>
            </div>

            {/* Sonar-Style Unassigned Apps Tray */}
            <AppDropZone
              dropTarget="unassigned"
              title="Apps to be routed"
              accentColor="#94a3b8"
              sessions={unassignedSessions}
              isDraggingAny={dragState !== null}
              isDropHover={dragState?.overTarget === "unassigned"}
              draggingKey={draggingKey}
              acceptDrop={true}
              onStartDrag={handleStartAppDrag}
              onHideApp={(proc) => void handleSetAppHidden(proc, true)}
            />
          </div>
        </section>

        {/* Bottom Row: Selected Channel Deterministic DSP Rack */}
        <DspPanel
          channel={activeChannel}
          channelIndex={selectedIndex}
          channelColor={resolveChannelColor(activeChannel.id, customColors)}
          streamerMode={preset.streamer_mode}
          nativeVirtualSpeakers={preset.native_virtual_speakers ?? false}
          sampleRate={devices.engine_sample_rate}
          micSidetoneGain={preset.mic_sidetone_gain ?? 0.75}
          meterRef={meterRef}
          spectrumRef={spectrumRef}
          onOpenRouter={() => {
            void refreshDevicesAndSessions();
            setRouterTab("virtual");
            setRouterOpen(true);
          }}
          onInputGainChange={handleInputGain}
          onDenoiseChange={handleDenoise}
          onGateChange={handleGate}
          onEqEnabledChange={handleEqEnabled}
          onEqBandChange={handleEqBand}
          onApplyEqBands={handleApplyEqBands}
          onToggleEqAb={handleToggleEqAb}
          onEnhancerChange={handleEnhancer}
          onSpatialChange={handleSpatial}
          onLevelerChange={handleLeveler}
          onCompressorChange={handleCompressor}
          onLimiterChange={handleLimiter}
          onMicSidetoneGainChange={handleMicSidetoneGain}
          onMicTestAction={handleMicTestAction}
        />
      </main>

      {routerOpen && (
        <AppRouterModal
          initialTab={routerTab}
          preset={preset}
          devices={devices}
          sessions={sessions}
          theme={theme}
          customColors={customColors}
          autostartEnabled={autostartEnabled}
          appVersion={appVersion}
          onOpenReleases={() => void mixerApi.openReleasesPage()}
          onClose={() => setRouterOpen(false)}
          onRefresh={() => void refreshDevicesAndSessions()}
          onAssignApp={(p, ch) => void handleAssignApp(p, ch)}
          onSetAppTrim={handleSetAppTrim}
          onSetOutputDevice={(b, d) => void handleSetOutputDevice(b, d)}
          onSetChannelOutputDevice={(ch, d) =>
            void handleSetChannelOutputDevice(ch, d)
          }
          onToggleLinkOutputs={() => void handleToggleLinkOutputs()}
          onSetQuickOutputs={(a, b) => void handleSetQuickOutputs(a, b)}
          onToggleQuickOutput={() => void handleToggleQuickOutput()}
          onSetChannelInputDevice={(ch, d) =>
            void handleSetChannelInputDevice(ch, d)
          }
          onSetAppHidden={(p, h) => void handleSetAppHidden(p, h)}
          onSetAutoRoute={(cfg) => void handleSetAutoRoute(cfg)}
          onClearAutoRouteIgnored={() => void handleClearAutoRouteIgnored()}
          onToggleShowTestGen={() => void handleToggleShowTestGen()}
          onSetDucking={(cfg) => void handleSetDucking(cfg)}
          onToggleVirtualDspMode={() => void handleToggleVirtualDspMode()}
          onToggleNativeVirtualSpeakers={() =>
            void handleToggleNativeVirtualSpeakers()
          }
          onSetOverlayHotkey={(hk) => void handleSetOverlayHotkey(hk)}
          onSetExtraHotkey={(act, hk) => void handleSetExtraHotkey(act, hk)}
          onSetPushTo={(cfg) => void handleSetPushTo(cfg)}
          onSetChimeConfig={(cfg) => void handleSetChimeConfig(cfg)}
          onPreviewChime={handlePreviewChime}
          onSetOsdConfig={(cfg) => void handleSetOsdConfig(cfg)}
          onPreviewOsdToast={handlePreviewOsdToast}
          onOpenUsbipDownload={() => void handleOpenUsbipDownload()}
          onLaunchUsbipInstaller={() => void handleLaunchUsbipInstaller()}
          onChangeTheme={handleChangeTheme}
          onChangeCustomColors={handleChangeCustomColors}
          onToggleAutostart={() => void handleToggleAutostart()}
          onInstallBootTask={() => void handleInstallBootTask()}
          onOpenSonarImport={() => setSonarImportOpen(true)}
          onExportFullBackup={handleExportFullBackup}
          onImportFullBackup={(json) => void handleImportFullBackup(json)}
          onUninstallAudioMix={handleUninstallAudioMix}
        />
      )}

      {sonarImportOpen && (
        <SonarImportModal
          onClose={() => setSonarImportOpen(false)}
          onImported={(imported, msg) => {
            setPreset(imported);
            void mixerApi.listPresets().then(setPresets);
            void refreshDevicesAndSessions();
            showToast(msg);
          }}
        />
      )}

      {dragState && (
        <div
          className="drag-ghost-pill"
          style={{
            left: dragState.x + 12,
            top: dragState.y - 12,
          }}
        >
          <Headphones size={11} />
          <span>{dragState.session.display_name.toUpperCase()}</span>
        </div>
      )}

      {toast && (
        <div className={`toast-banner ${toast.isError ? "error" : ""}`}>
          <span>{toast.text}</span>
          {toast.actionLabel && toast.onAction && (
            <button
              className="toast-action-btn"
              onClick={() => {
                toast.onAction?.();
                setToast(null);
              }}
            >
              <FolderOpen size={12} /> {toast.actionLabel}
            </button>
          )}
          <button
            className="toast-close-btn"
            onClick={() => setToast(null)}
            title="Dismiss"
          >
            <X size={12} />
          </button>
        </div>
      )}
    </div>
  );
}

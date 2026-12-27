import React, { useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowLeftRight,
  AudioLines,
  Bell,
  BookOpen,
  Cable,
  Check,
  ChevronDown,
  ChevronRight,
  ChevronUp,
  Download,
  ExternalLink,
  Eye,
  EyeOff,
  Headphones,
  Keyboard,
  Layers,
  Link2,
  Loader2,
  Mic,
  Monitor,
  Palette,
  Power,
  Radio,
  RefreshCw,
  RotateCcw,
  Search,
  Settings,
  ShieldAlert,
  ShieldCheck,
  Sliders,
  Sparkles,
  Speaker,
  Trash2,
  Unlink,
  Upload,
  Volume2,
  VolumeX,
  Waves,
  X,
} from "lucide-react";
import {
  AppAudioSession,
  AudioDeviceList,
  AutoRouteConfig,
  BusId,
  CHANNEL_META,
  CHANNEL_ORDER,
  ChannelId,
  ChimeConfig,
  ChimeKind,
  DuckingConfig,
  ExtraHotkeyAction,
  MixerPreset,
  OsdConfig,
  OsdPosition,
  PushToConfig,
  PushToMode,
  UpdateCheckResult,
} from "../types/mixer";
import {
  CustomColorConfig,
  resolveChannelColor,
  THEMES,
  ThemeId,
} from "../themes";
import { isTauriRuntime, mixerApi } from "../utils/tauriBridge";
import { DOC_CATEGORIES, DocCategory, USER_DOCS } from "../data/userDocs";
import { HotkeyRecorder } from "./HotkeyRecorder";

export type SettingsTab =
  | "apps"
  | "devices"
  | "virtual"
  | "automation"
  | "appearance"
  | "system"
  | "about";

interface AppRouterModalProps {
  initialTab?: SettingsTab;
  preset: MixerPreset;
  devices: AudioDeviceList;
  sessions: AppAudioSession[];
  theme: ThemeId;
  customColors: CustomColorConfig;
  autostartEnabled: boolean;
  appVersion: string;
  onOpenReleases: () => void;
  onClose: () => void;
  onRefresh: () => void;
  onAssignApp: (processName: string, channel: ChannelId | null) => void;
  onSetAppTrim: (processName: string, volume: number, muted: boolean) => void;
  onSetOutputDevice: (bus: BusId, device: string | null) => void;
  onSetChannelOutputDevice: (channel: ChannelId, device: string | null) => void;
  onToggleLinkOutputs: () => void;
  onSetQuickOutputs: (outputA: string | null, outputB: string | null) => void;
  onToggleQuickOutput: () => void;
  onSetChannelInputDevice: (channel: ChannelId, device: string | null) => void;
  onSetAppHidden: (processName: string, hidden: boolean) => void;
  onSetAutoRoute: (cfg: AutoRouteConfig) => void;
  onClearAutoRouteIgnored: () => void;
  onToggleShowTestGen: () => void;
  onSetDucking: (cfg: DuckingConfig) => void;
  onToggleVirtualDspMode: () => void;
  onToggleNativeVirtualSpeakers: () => void;
  onSetOverlayHotkey: (hotkey: string) => void;
  onSetExtraHotkey: (action: ExtraHotkeyAction, hotkey: string) => void;
  onSetPushTo: (cfg: PushToConfig) => void;
  onSetChimeConfig: (cfg: ChimeConfig) => void;
  onPreviewChime: (kind: ChimeKind) => void;
  onSetOsdConfig: (cfg: OsdConfig) => void;
  onPreviewOsdToast: () => void;
  onOpenUsbipDownload: () => void;
  onLaunchUsbipInstaller: () => void;
  onChangeTheme: (theme: ThemeId) => void;
  onChangeCustomColors: (colors: CustomColorConfig) => void;
  onToggleAutostart: () => void;
  onInstallBootTask: () => Promise<void> | void;
  onOpenSonarImport: () => void;
  onExportFullBackup: () => Promise<boolean>;
  onImportFullBackup: (json: string) => void;
  onUninstallAudioMix: (keepData: boolean, removeUsbipDriver: boolean) => Promise<void>;
}

type AppFilter = "all" | "unrouted" | ChannelId | "hidden";

const APP_CHANNELS: ChannelId[] = ["game", "chat", "media", "aux"];

const HOTKEY_CHOICES: { value: string; label: string; hint?: string }[] = [
  { value: "Ctrl+Alt+M", label: "Ctrl + Alt + M", hint: "Default" },
  { value: "F9", label: "F9", hint: "Single key" },
  { value: "Win+Alt+A", label: "Win + Alt + A" },
  { value: "Alt+Shift+M", label: "Alt + Shift + M" },
];

const EXTRA_HOTKEY_ROWS: {
  action: ExtraHotkeyAction;
  label: string;
  desc: string;
}[] = [
  {
    action: "mic_mute",
    label: "Mic Mute Toggle",
    desc: "Toggles hardware mic mute + Alias LED + tray badge",
  },
  {
    action: "master_mute",
    label: "Master Mute Toggle",
    desc: "Mutes Personal Master Bus + Windows system volume",
  },
  {
    action: "chatmix_game",
    label: "ChatMix → More Game",
    desc: "Nudges ChatMix 15% toward Game audio",
  },
  {
    action: "chatmix_chat",
    label: "ChatMix → More Chat",
    desc: "Nudges ChatMix 15% toward Voice Chat",
  },
  {
    action: "output_switch",
    label: "Output Switch (A ↔ B)",
    desc: "Instantly flips between pinned Output A and Output B",
  },
];

const PUSH_TO_QUICK_KEYS = ["Mouse4", "Mouse5", "CapsLock", "RightCtrl", "Pause"];

export const AppRouterModal: React.FC<AppRouterModalProps> = ({
  initialTab = "apps",
  preset,
  devices,
  sessions,
  theme,
  customColors,
  autostartEnabled,
  appVersion,
  onOpenReleases,
  onClose,
  onRefresh,
  onAssignApp,
  onSetAppTrim,
  onSetOutputDevice,
  onSetChannelOutputDevice,
  onToggleLinkOutputs,
  onSetQuickOutputs,
  onToggleQuickOutput,
  onSetChannelInputDevice,
  onSetAppHidden,
  onSetAutoRoute,
  onClearAutoRouteIgnored,
  onToggleShowTestGen,
  onSetDucking,
  onToggleVirtualDspMode,
  onToggleNativeVirtualSpeakers,
  onSetOverlayHotkey,
  onSetExtraHotkey,
  onSetPushTo,
  onSetChimeConfig,
  onPreviewChime,
  onSetOsdConfig,
  onPreviewOsdToast,
  onOpenUsbipDownload,
  onLaunchUsbipInstaller,
  onChangeTheme,
  onChangeCustomColors,
  onToggleAutostart,
  onInstallBootTask,
  onOpenSonarImport,
  onExportFullBackup,
  onImportFullBackup,
  onUninstallAudioMix,
}) => {
  const [activeTab, setActiveTab] = useState<SettingsTab>(initialTab);
  const [appSearch, setAppSearch] = useState("");
  const [appFilter, setAppFilter] = useState<AppFilter>("all");
  const [showAdvancedInputs, setShowAdvancedInputs] = useState(
    () => !(preset.native_virtual_speakers || preset.virtual_dsp_mode)
  );
  const [showAllThemes, setShowAllThemes] = useState(false);
  const [installingBootTask, setInstallingBootTask] = useState(false);
  const [uninstallOpen, setUninstallOpen] = useState(false);
  const [uninstallKeepData, setUninstallKeepData] = useState(true);
  const [uninstallBackupFirst, setUninstallBackupFirst] = useState(false);
  const [uninstallRemoveDriver, setUninstallRemoveDriver] = useState(false);
  const [uninstalling, setUninstalling] = useState(false);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [downloadingUpdate, setDownloadingUpdate] = useState(false);
  const [updateInfo, setUpdateInfo] = useState<UpdateCheckResult | null>(null);
  const [updateError, setUpdateError] = useState<string | null>(null);
  const [docSearch, setDocSearch] = useState("");
  const [docCategory, setDocCategory] = useState<"all" | DocCategory>("all");
  const [openDocIds, setOpenDocIds] = useState<Record<string, boolean>>({
    "quick-start": true,
  });
  const backupInputRef = useRef<HTMLInputElement | null>(null);

  const toggleDoc = (id: string) => {
    setOpenDocIds((prev) => ({ ...prev, [id]: !prev[id] }));
  };

  const filteredDocs = useMemo(() => {
    const q = docSearch.trim().toLowerCase();
    return USER_DOCS.filter((sec) => {
      if (docCategory !== "all" && sec.category !== docCategory) return false;
      if (!q) return true;
      return (
        sec.title.toLowerCase().includes(q) ||
        sec.summary.toLowerCase().includes(q) ||
        sec.points.some(
          (p) =>
            p.label.toLowerCase().includes(q) ||
            p.detail.toLowerCase().includes(q)
        ) ||
        (sec.tip?.toLowerCase().includes(q) ?? false)
      );
    });
  }, [docSearch, docCategory]);

  const handleCheckForUpdates = async () => {
    setCheckingUpdate(true);
    setUpdateError(null);
    try {
      const res = await mixerApi.checkForUpdates();
      setUpdateInfo(res);
    } catch (err) {
      setUpdateError(String(err));
    } finally {
      setCheckingUpdate(false);
    }
  };

  const handleDownloadAndInstallUpdate = async () => {
    if (!updateInfo?.download_url) {
      onOpenReleases();
      return;
    }
    setDownloadingUpdate(true);
    setUpdateError(null);
    try {
      await mixerApi.downloadAndRunUpdate(
        updateInfo.download_url,
        updateInfo.asset_name ?? "AudioMix_update_x64-setup.exe"
      );
    } catch (err) {
      setUpdateError(String(err));
    } finally {
      setDownloadingUpdate(false);
    }
  };

  useEffect(() => {
    setActiveTab(initialTab);
  }, [initialTab]);

  // Press Escape to close modal cleanly
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose]);

  const channelColor = (chId: ChannelId) =>
    resolveChannelColor(chId, customColors).color;

  const hiddenSet = useMemo(
    () => new Set(preset.hidden_apps.map((h) => h.toLowerCase())),
    [preset.hidden_apps]
  );

  useEffect(() => {
    if (appFilter === "hidden" && preset.hidden_apps.length === 0) {
      setAppFilter("all");
    }
  }, [appFilter, preset.hidden_apps.length]);

  const isVirtualDsp = Boolean(
    preset.native_virtual_speakers || preset.virtual_dsp_mode
  );
  const physicalOutputs = useMemo(
    () => devices.outputs.filter((d) => !isVirtualDsp || !d.is_virtual),
    [devices.outputs, isVirtualDsp]
  );

  const native = devices.native_virtual ?? {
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
  };
  const attachedCount = native.attached_mask.filter(Boolean).length;
  const installerFileName = native.downloaded_installer_path
    ? native.downloaded_installer_path.split(/[\\/]/).pop() ?? "USBip installer"
    : null;

  const duck: DuckingConfig = preset.ducking ?? {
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

  const autoRoute: AutoRouteConfig = preset.auto_route ?? {
    enabled: true,
    auto_games: true,
    auto_media: true,
    auto_chat: true,
  };
  const ignoredAutoCount = preset.auto_route_ignored?.length ?? 0;

  const pushTo: PushToConfig = preset.push_to ?? {
    mode: "off",
    key: "",
    release_delay_ms: 150,
  };
  const osd: OsdConfig = preset.osd ?? {
    enabled: true,
    position: "top_right",
    duration_ms: 1800,
  };
  const chimes: ChimeConfig = preset.chimes ?? {
    enabled: true,
    volume: 0.35,
    on_mic_mute: true,
    on_output_switch: true,
    on_profile_change: true,
  };

  const unroutedCount = useMemo(
    () =>
      sessions.filter(
        (s) =>
          s.kind === "playback" &&
          s.assigned_channel === null &&
          !hiddenSet.has(s.process_name.toLowerCase())
      ).length,
    [sessions, hiddenSet]
  );

  const filteredSessions = useMemo(() => {
    const q = appSearch.trim().toLowerCase();
    return sessions
      .filter((s) => {
        const isHidden = hiddenSet.has(s.process_name.toLowerCase());
        if (appFilter === "hidden") return isHidden;
        if (appFilter === "unrouted")
          return s.kind === "playback" && s.assigned_channel === null && !isHidden;
        if (appFilter === "mic") return s.kind === "capture";
        if (APP_CHANNELS.includes(appFilter as ChannelId)) {
          return s.assigned_channel === appFilter;
        }
        return true;
      })
      .filter((s) => {
        if (!q) return true;
        return (
          s.display_name.toLowerCase().includes(q) ||
          s.process_name.toLowerCase().includes(q)
        );
      })
      .sort((a, b) => {
        if (a.kind !== b.kind) return a.kind === "playback" ? -1 : 1;
        return a.display_name.localeCompare(b.display_name);
      });
  }, [sessions, appFilter, appSearch, hiddenSet]);

  const handleRunInstallBootTask = async () => {
    setInstallingBootTask(true);
    try {
      await onInstallBootTask();
    } finally {
      setInstallingBootTask(false);
    }
  };

  const handleBackupFile = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === "string") {
        onImportFullBackup(reader.result);
      }
    };
    reader.readAsText(file);
    e.target.value = "";
  };

  const currentHotkey =
    preset.overlay_hotkey && preset.overlay_hotkey.trim() !== ""
      ? preset.overlay_hotkey
      : "None";

  const activeThemeMeta = THEMES.find((t) => t.id === theme) ?? THEMES[0];

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div
        className="modal-panel settings-modal"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Top Modal Header */}
        <div className="modal-header">
          <div style={{ display: "flex", alignItems: "center", gap: 10, minWidth: 0 }}>
            <div className="settings-header-icon">
              <Cable size={15} color="#ffffff" />
            </div>
            <div style={{ minWidth: 0 }}>
              <div style={{ fontWeight: 700, fontSize: 13.5, letterSpacing: "0.02em" }}>
                AudioMix Control Center
              </div>
              <div className="settings-header-meta">
                <span>{devices.engine_sample_rate} Hz WASAPI</span>
                <span>·</span>
                <span
                  style={{
                    color: preset.native_virtual_speakers
                      ? "#34d399"
                      : "var(--text-muted)",
                  }}
                >
                  {preset.native_virtual_speakers
                    ? `Native 4-Ch DSP (${attachedCount}/4 Live)`
                    : preset.virtual_dsp_mode
                      ? "External Cable DSP"
                      : "Windows App Mix"}
                </span>
                <span>·</span>
                <span className="settings-meta-truncate">
                  {devices.active_personal_output ??
                    preset.personal_output_device ??
                    "System Default"}
                </span>
              </div>
            </div>
          </div>

          <div style={{ display: "flex", gap: 6, flexShrink: 0 }}>
            <button
              className="btn small"
              onClick={onRefresh}
              title="Rescan Windows audio endpoints and running apps"
            >
              <RefreshCw size={12} /> Refresh
            </button>
            <button className="btn small" onClick={onClose} title="Close (Esc)">
              <X size={13} /> Close
            </button>
          </div>
        </div>

        {/* Two-Pane Body: Navigation Sidebar + Focused Content Pane */}
        <div className="settings-layout">
          <nav className="settings-sidebar" aria-label="Control Center sections">
            <div className="settings-nav-section-label">ROUTING &amp; AUDIO</div>
            <button
              className={`settings-nav-btn ${activeTab === "apps" ? "active" : ""}`}
              onClick={() => setActiveTab("apps")}
            >
              <Layers size={14} />
              <span className="settings-nav-label">App Routing</span>
              <span
                className={`settings-nav-badge ${unroutedCount > 0 ? "warn" : ""}`}
                title={
                  unroutedCount > 0
                    ? `${unroutedCount} unrouted playback app${unroutedCount === 1 ? "" : "s"}`
                    : `${sessions.length} detected sessions`
                }
              >
                {unroutedCount > 0 ? `${unroutedCount} new` : sessions.length}
              </span>
            </button>

            <button
              className={`settings-nav-btn ${activeTab === "devices" ? "active" : ""}`}
              onClick={() => setActiveTab("devices")}
            >
              <Headphones size={14} />
              <span className="settings-nav-label">Audio Devices</span>
              <span className="settings-nav-badge">{physicalOutputs.length}</span>
            </button>

            <button
              className={`settings-nav-btn ${activeTab === "virtual" ? "active" : ""}`}
              onClick={() => setActiveTab("virtual")}
            >
              <Speaker size={14} />
              <span className="settings-nav-label">Virtual Speakers</span>
              <span
                className={`settings-nav-badge ${
                  preset.native_virtual_speakers && attachedCount === 4
                    ? "ok"
                    : !native.usbip_installed
                      ? "warn"
                      : ""
                }`}
              >
                {preset.native_virtual_speakers ? `${attachedCount}/4` : "OFF"}
              </span>
            </button>

            <div className="settings-nav-section-label" style={{ marginTop: 8 }}>
              PREFERENCES
            </div>
            <button
              className={`settings-nav-btn ${activeTab === "automation" ? "active" : ""}`}
              onClick={() => setActiveTab("automation")}
            >
              <Sliders size={14} />
              <span className="settings-nav-label">Controls &amp; HUD</span>
              {duck.enabled && <span className="settings-nav-badge ok">ON</span>}
            </button>

            <button
              className={`settings-nav-btn ${activeTab === "appearance" ? "active" : ""}`}
              onClick={() => setActiveTab("appearance")}
            >
              <Palette size={14} />
              <span className="settings-nav-label">Appearance</span>
              <span className="settings-nav-swatch-dot" style={{ background: activeThemeMeta.swatches[1] }} />
            </button>

            <button
              className={`settings-nav-btn ${activeTab === "system" ? "active" : ""}`}
              onClick={() => setActiveTab("system")}
            >
              <Settings size={14} />
              <span className="settings-nav-label">System &amp; Import</span>
              {autostartEnabled && <span className="settings-nav-badge ok">BOOT</span>}
            </button>

            <button
              className={`settings-nav-btn ${activeTab === "about" ? "active" : ""}`}
              onClick={() => setActiveTab("about")}
            >
              <BookOpen size={14} />
              <span className="settings-nav-label">About &amp; Docs</span>
              <span className="settings-nav-badge">v{appVersion}</span>
            </button>

            <div className="settings-sidebar-footer">
              <div className="settings-quick-stat">
                <span>HUD Key</span>
                <code>{currentHotkey}</code>
              </div>
              <div className="settings-quick-stat">
                <span>Startup</span>
                <span style={{ color: autostartEnabled ? "#34d399" : "var(--text-muted)" }}>
                  {autostartEnabled ? "Enabled" : "Manual"}
                </span>
              </div>
              <div className="settings-quick-stat">
                <span>Version</span>
                <code>v{appVersion}</code>
              </div>
            </div>
          </nav>

          <div className="settings-content">
            {/* ==================== TAB 1: APP ROUTING ==================== */}
            {activeTab === "apps" && (
              <div className="settings-pane">
                <div className="settings-pane-head">
                  <div>
                    <div className="settings-pane-title">Running Windows Audio Apps</div>
                    <div className="settings-pane-sub">
                      Click a channel to route an app into its dedicated fader, 10-band EQ &amp; DSP. Use the inline trim slider &amp; mute button to balance individual apps inside the same channel (double-click slider to reset to 100%).
                    </div>
                  </div>
                </div>

                {/* Smart Auto-Routing Rules */}
                <div
                  className="settings-card compact"
                  style={{
                    borderColor: autoRoute.enabled
                      ? "var(--accent-personal-border)"
                      : "var(--border-subtle)",
                  }}
                >
                  <div className="dsp-module-header" style={{ flexWrap: "wrap", gap: 6 }}>
                    <span className="settings-card-label">
                      <Sparkles size={12} color="var(--accent-personal)" />
                      SMART AUTO-ROUTING (NEW APPS &amp; GAMES)
                    </span>
                    <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                      {ignoredAutoCount > 0 && (
                        <button
                          className="btn small"
                          onClick={onClearAutoRouteIgnored}
                          title="Allow Smart Auto-Route to re-assign apps you previously unassigned"
                        >
                          <RotateCcw size={10} /> Reset {ignoredAutoCount} manual
                        </button>
                      )}
                      <button
                        className={`btn small ${autoRoute.enabled ? "active" : ""}`}
                        onClick={() =>
                          onSetAutoRoute({ ...autoRoute, enabled: !autoRoute.enabled })
                        }
                      >
                        <Power size={10} /> {autoRoute.enabled ? "Auto: ON" : "Auto: OFF"}
                      </button>
                    </div>
                  </div>
                  <div className="autoroute-chips-row">
                    <button
                      className={`toggle-chip ${autoRoute.auto_games ? "active" : ""}`}
                      disabled={!autoRoute.enabled}
                      style={
                        autoRoute.enabled && autoRoute.auto_games
                          ? {
                              borderColor: channelColor("game"),
                              color: channelColor("game"),
                              background: `${channelColor("game")}20`,
                            }
                          : undefined
                      }
                      onClick={() =>
                        onSetAutoRoute({
                          ...autoRoute,
                          auto_games: !autoRoute.auto_games,
                        })
                      }
                      title="Steam, Epic, Riot, Battle.net, XboxGames, GOG, EA, Ubisoft & Unreal games -> GAME"
                    >
                      {autoRoute.auto_games && <Check size={10} />} Games → GAME
                    </button>
                    <button
                      className={`toggle-chip ${autoRoute.auto_media ? "active" : ""}`}
                      disabled={!autoRoute.enabled}
                      style={
                        autoRoute.enabled && autoRoute.auto_media
                          ? {
                              borderColor: channelColor("media"),
                              color: channelColor("media"),
                              background: `${channelColor("media")}20`,
                            }
                          : undefined
                      }
                      onClick={() =>
                        onSetAutoRoute({
                          ...autoRoute,
                          auto_media: !autoRoute.auto_media,
                        })
                      }
                      title="Browsers (Firefox, Chrome, Edge, Brave) & music players (Spotify, YouTube Music, VLC) -> MEDIA"
                    >
                      {autoRoute.auto_media && <Check size={10} />} Browsers &amp; Music → MEDIA
                    </button>
                    <button
                      className={`toggle-chip ${autoRoute.auto_chat ? "active" : ""}`}
                      disabled={!autoRoute.enabled}
                      style={
                        autoRoute.enabled && autoRoute.auto_chat
                          ? {
                              borderColor: channelColor("chat"),
                              color: channelColor("chat"),
                              background: `${channelColor("chat")}20`,
                            }
                          : undefined
                      }
                      onClick={() =>
                        onSetAutoRoute({
                          ...autoRoute,
                          auto_chat: !autoRoute.auto_chat,
                        })
                      }
                      title="Voice & comms apps (TeamSpeak, Mumble, Zoom, Teams, Slack) -> CHAT"
                    >
                      {autoRoute.auto_chat && <Check size={10} />} Voice Apps → CHAT
                    </button>
                  </div>
                </div>

                {/* Search + Channel Filter Bar */}
                <div className="app-filter-bar">
                  <div className="app-search-box">
                    <Search size={13} color="var(--text-muted)" />
                    <input
                      type="text"
                      value={appSearch}
                      onChange={(e) => setAppSearch(e.target.value)}
                      placeholder="Search apps (Discord, Firefox, Steam...)"
                    />
                    {appSearch && (
                      <button
                        className="app-search-clear"
                        onClick={() => setAppSearch("")}
                        title="Clear search"
                      >
                        <X size={11} />
                      </button>
                    )}
                  </div>

                  <div className="filter-pill-row">
                    {(
                      [
                        { id: "all", label: `All (${sessions.length})` },
                        {
                          id: "unrouted",
                          label: `Unrouted (${unroutedCount})`,
                        },
                        ...APP_CHANNELS.map((c) => ({
                          id: c,
                          label: CHANNEL_META[c].label,
                          color: channelColor(c),
                        })),
                        { id: "mic", label: "MIC", color: channelColor("mic") },
                        ...(preset.hidden_apps.length > 0
                          ? [
                              {
                                id: "hidden" as AppFilter,
                                label: `Hidden (${preset.hidden_apps.length})`,
                              },
                            ]
                          : []),
                      ] as { id: AppFilter; label: string; color?: string }[]
                    ).map((pill) => {
                      const active = appFilter === pill.id;
                      return (
                        <button
                          key={pill.id}
                          className={`filter-pill ${active ? "active" : ""}`}
                          style={
                            active && pill.color
                              ? {
                                  borderColor: pill.color,
                                  color: pill.color,
                                  background: `${pill.color}20`,
                                }
                              : undefined
                          }
                          onClick={() => setAppFilter(pill.id)}
                        >
                          {pill.label}
                        </button>
                      );
                    })}
                  </div>
                </div>

                {/* App Session List */}
                {filteredSessions.length === 0 ? (
                  <div className="settings-empty-box">
                    {sessions.length === 0 ? (
                      <>
                        No active external Windows audio sessions detected right now.
                        <br />
                        Play audio in a game, Discord, Spotify, or browser and click <b>Refresh</b>.
                      </>
                    ) : (
                      <>No apps match the current filter.</>
                    )}
                  </div>
                ) : (
                  <div className="app-sessions-list">
                    {filteredSessions.map((s) => {
                      const isHidden = hiddenSet.has(s.process_name.toLowerCase());
                      const accent =
                        s.kind === "capture"
                          ? channelColor("mic")
                          : s.assigned_channel
                            ? channelColor(s.assigned_channel)
                            : "rgba(148, 163, 184, 0.35)";
                      const peakPct = Math.min(100, Math.round(s.peak * 100));

                      return (
                        <div
                          key={`${s.process_name.toLowerCase()}-${s.kind}`}
                          className="app-card-row"
                          style={{ "--row-accent": accent } as React.CSSProperties}
                        >
                          <div className="app-card-accent" />
                          <div className="app-card-info">
                            <div className="app-card-title-line">
                              <span
                                className={`status-dot ${s.is_active ? "" : "warn"}`}
                                style={{
                                  opacity: s.is_active ? 1 : 0.35,
                                  flexShrink: 0,
                                }}
                                title={s.is_active ? "Actively playing audio" : "Idle session"}
                              />
                              <span className="app-card-name">{s.display_name}</span>
                              <span className="app-card-proc">{s.process_name}</span>
                              {s.muted && <span className="app-tag muted">MUTED</span>}
                              {isHidden && <span className="app-tag">HIDDEN</span>}
                            </div>
                            <div className="app-card-meter-line">
                              <div className="app-mini-meter-track">
                                <div
                                  className="app-mini-meter-fill"
                                  style={{
                                    width: `${peakPct}%`,
                                    background: accent,
                                  }}
                                />
                              </div>
                              <span className="app-card-stats">
                                Peak {peakPct}%
                              </span>
                              {s.kind === "playback" && (
                                <div className="app-trim-control">
                                  <button
                                    className={`app-trim-mute-btn ${s.trim_muted ? "muted" : ""}`}
                                    onClick={() =>
                                      onSetAppTrim(
                                        s.process_name,
                                        s.trim_volume ?? 1,
                                        !s.trim_muted
                                      )
                                    }
                                    title={
                                      s.trim_muted
                                        ? `Unmute ${s.display_name}`
                                        : `Mute ${s.display_name} only (leaves rest of channel audible)`
                                    }
                                  >
                                    {s.trim_muted ? (
                                      <VolumeX size={11} />
                                    ) : (
                                      <Volume2 size={11} />
                                    )}
                                  </button>
                                  <input
                                    type="range"
                                    min={0}
                                    max={1}
                                    step={0.01}
                                    value={s.trim_volume ?? 1}
                                    onChange={(e) =>
                                      onSetAppTrim(
                                        s.process_name,
                                        parseFloat(e.target.value),
                                        s.trim_muted
                                      )
                                    }
                                    onWheel={(e) => {
                                      e.preventDefault();
                                      const cur = s.trim_volume ?? 1;
                                      const delta = e.deltaY < 0 ? 0.02 : -0.02;
                                      const next =
                                        Math.round(
                                          Math.max(0, Math.min(1, cur + delta)) *
                                            100
                                        ) / 100;
                                      onSetAppTrim(
                                        s.process_name,
                                        next,
                                        s.trim_muted
                                      );
                                    }}
                                    onDoubleClick={() =>
                                      onSetAppTrim(s.process_name, 1.0, false)
                                    }
                                    className="app-trim-slider"
                                    title="Per-app volume trim · Scroll to fine-tune · Double-click to reset to 100%"
                                  />
                                  <span
                                    className={`app-trim-pct ${
                                      s.trim_muted
                                        ? "muted"
                                        : (s.trim_volume ?? 1) < 0.995
                                          ? "trimmed"
                                          : ""
                                    }`}
                                  >
                                    {Math.round((s.trim_volume ?? 1) * 100)}%
                                  </span>
                                </div>
                              )}
                            </div>
                          </div>

                          <div className="route-pills">
                            {s.kind === "capture" ? (
                              <span
                                className="btn small"
                                style={{
                                  background: `${channelColor("mic")}22`,
                                  borderColor: channelColor("mic"),
                                  color: channelColor("mic"),
                                  cursor: "default",
                                }}
                              >
                                <Mic size={10} /> MIC
                              </span>
                            ) : (
                              <>
                                {APP_CHANNELS.map((chId) => {
                                  const active = s.assigned_channel === chId;
                                  const col = channelColor(chId);
                                  return (
                                    <button
                                      key={chId}
                                      className={`route-seg-btn ${active ? "active" : ""}`}
                                      style={
                                        active
                                          ? {
                                              background: `${col}26`,
                                              borderColor: col,
                                              color: col,
                                            }
                                          : undefined
                                      }
                                      onClick={() =>
                                        onAssignApp(
                                          s.process_name,
                                          active ? null : chId
                                        )
                                      }
                                    >
                                      {CHANNEL_META[chId].label}
                                    </button>
                                  );
                                })}
                                <button
                                  className={`btn small ${isHidden ? "active" : ""}`}
                                  onClick={() =>
                                    onSetAppHidden(s.process_name, !isHidden)
                                  }
                                  title={
                                    isHidden
                                      ? "Restore app to Apps to be routed"
                                      : "Hide app from Apps to be routed"
                                  }
                                >
                                  {isHidden ? <Eye size={11} /> : <EyeOff size={11} />}
                                </button>
                              </>
                            )}
                          </div>
                        </div>
                      );
                    })}
                  </div>
                )}

                {/* Hidden Apps Restore Chips */}
                {preset.hidden_apps.length > 0 && (
                  <div className="settings-card compact">
                    <div className="dsp-module-header">
                      <span>Hidden Apps ({preset.hidden_apps.length})</span>
                      <span style={{ fontSize: 10, color: "var(--text-muted)", textTransform: "none" }}>
                        Click any app to restore it to &quot;Apps to be routed&quot;
                      </span>
                    </div>
                    <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
                      {preset.hidden_apps.map((proc) => (
                        <button
                          key={proc}
                          className="btn small"
                          onClick={() => onSetAppHidden(proc, false)}
                          title={`Restore ${proc} to Apps to be routed`}
                        >
                          <Eye size={11} /> {proc}
                        </button>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            )}

            {/* ==================== TAB 2: AUDIO DEVICES ==================== */}
            {activeTab === "devices" && (
              <div className="settings-pane">
                <div className="settings-pane-head">
                  <div>
                    <div className="settings-pane-title">Speakers, Headphones &amp; Microphone</div>
                    <div className="settings-pane-sub">
                      Choose your physical listening output, optional OBS Stream output, and hardware microphone.
                    </div>
                  </div>
                </div>

                {/* Primary Output Buses */}
                <div className="device-grid">
                  <div className="settings-card">
                    <div className="settings-card-label" style={{ color: "#38bdf8" }}>
                      <Headphones size={13} /> PERSONAL MIX OUTPUT
                    </div>
                    <div className="settings-card-hint">
                      Your physical headphones or speakers (Master Bus destination).
                    </div>
                    <select
                      value={preset.personal_output_device ?? ""}
                      onChange={(e) =>
                        onSetOutputDevice("personal", e.target.value || null)
                      }
                    >
                      <option value="">System Default Output</option>
                      {physicalOutputs.map((d) => (
                        <option key={d.name} value={d.name}>
                          {d.is_virtual ? "[Virtual] " : ""}
                          {d.name} ({d.sample_rate} Hz)
                        </option>
                      ))}
                    </select>
                  </div>

                  <div className="settings-card">
                    <div className="settings-card-label" style={{ color: "#c084fc" }}>
                      <Radio size={13} /> STREAM MIX OUTPUT (OBS / CAPTURE)
                    </div>
                    <div className="settings-card-hint">
                      Optional secondary bus when Streamer Mode is enabled.
                    </div>
                    <select
                      value={preset.stream_output_device ?? ""}
                      onChange={(e) =>
                        onSetOutputDevice("stream", e.target.value || null)
                      }
                    >
                      <option value="">Disabled (No Secondary Bus)</option>
                      {devices.outputs.map((d) => (
                        <option key={d.name} value={d.name}>
                          {d.is_virtual ? "[Virtual] " : ""}
                          {d.name} ({d.sample_rate} Hz)
                        </option>
                      ))}
                    </select>
                  </div>
                </div>

                {/* 1-Click Quick Output Switcher (A <-> B) */}
                <div className="settings-card">
                  <div className="dsp-module-header">
                    <div>
                      <div className="settings-card-label" style={{ color: "#34d399" }}>
                        <ArrowLeftRight size={13} /> 1-CLICK OUTPUT SWITCHER (HEADPHONES ↔ SPEAKERS)
                      </div>
                      <div className="settings-card-hint" style={{ marginTop: 2 }}>
                        Pin two favorite physical outputs to toggle instantly from the Top Bar button or your Output Switch global hotkey.
                      </div>
                    </div>
                    <button
                      className="btn small active"
                      onClick={onToggleQuickOutput}
                      disabled={physicalOutputs.length < 2}
                      title="Swap active output between Output A and Output B right now"
                    >
                      <ArrowLeftRight size={11} /> Swap A ↔ B
                    </button>
                  </div>
                  <div className="settings-2col">
                    <div className="settings-subcard">
                      <span style={{ fontWeight: 700, fontSize: 10.5, color: "#38bdf8" }}>
                        OUTPUT A (E.G. HEADPHONES)
                      </span>
                      <select
                        value={preset.quick_output_a ?? ""}
                        onChange={(e) =>
                          onSetQuickOutputs(
                            e.target.value || null,
                            preset.quick_output_b ?? null
                          )
                        }
                        style={{ fontSize: 11 }}
                      >
                        <option value="">Auto-Pick Primary Output</option>
                        {physicalOutputs.map((d) => (
                          <option key={d.name} value={d.name}>
                            {d.name}
                          </option>
                        ))}
                      </select>
                    </div>
                    <div className="settings-subcard">
                      <span style={{ fontWeight: 700, fontSize: 10.5, color: "#34d399" }}>
                        OUTPUT B (E.G. MONITOR / SPEAKERS)
                      </span>
                      <select
                        value={preset.quick_output_b ?? ""}
                        onChange={(e) =>
                          onSetQuickOutputs(
                            preset.quick_output_a ?? null,
                            e.target.value || null
                          )
                        }
                        style={{ fontSize: 11 }}
                      >
                        <option value="">Auto-Pick Secondary Output</option>
                        {physicalOutputs.map((d) => (
                          <option key={d.name} value={d.name}>
                            {d.name}
                          </option>
                        ))}
                      </select>
                    </div>
                  </div>
                </div>

                {/* Per-Channel Playback Output Routing */}
                <div className="settings-card">
                  <div className="dsp-module-header">
                    <div>
                      <div style={{ fontWeight: 700, fontSize: 11.5, color: "var(--text-primary)" }}>
                        Playback Channel Outputs (Game / Chat / Media / Aux)
                      </div>
                      <div className="settings-card-hint" style={{ marginTop: 2 }}>
                        {preset.link_output_devices
                          ? "All 4 playback channels are linked to your Personal Mix Output above."
                          : "Unlinked: assign each channel to a separate physical speaker or headset."}
                      </div>
                    </div>
                    <button
                      className={`btn small ${preset.link_output_devices ? "active" : ""}`}
                      onClick={onToggleLinkOutputs}
                    >
                      {preset.link_output_devices ? (
                        <Link2 size={11} />
                      ) : (
                        <Unlink size={11} />
                      )}
                      {preset.link_output_devices ? "Linked All: ON" : "Linked All: OFF"}
                    </button>
                  </div>

                  {!preset.link_output_devices && (
                    <div className="settings-4col">
                      {APP_CHANNELS.map((id, idx) => {
                        const ch = preset.channels[idx];
                        const col = channelColor(id);
                        return (
                          <div key={id} className="settings-subcard">
                            <span style={{ fontWeight: 700, fontSize: 11, color: col }}>
                              {CHANNEL_META[id].label} OUT
                            </span>
                            <select
                              value={ch.output_device ?? preset.personal_output_device ?? ""}
                              onChange={(e) =>
                                onSetChannelOutputDevice(id, e.target.value || null)
                              }
                              style={{ fontSize: 11 }}
                            >
                              <option value="">System Default Output</option>
                              {physicalOutputs.map((d) => (
                                <option key={d.name} value={d.name}>
                                  {d.is_virtual ? "[Virtual] " : ""}
                                  {d.name}
                                </option>
                              ))}
                            </select>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>

                {/* Microphone Input Hero Card */}
                <div className="settings-card">
                  <div className="settings-card-label" style={{ color: channelColor("mic") }}>
                    <Mic size={13} /> MICROPHONE INPUT &amp; HARDWARE MUTE TARGET
                  </div>
                  <div className="settings-card-hint">
                    Feeds the MIC channel&apos;s AI RNNoise, Gate, 10-band EQ, De-Esser &amp; Compressor, and links two-way hardware mute (including SteelSeries Alias LED sync).
                  </div>
                  <select
                    value={preset.channels[4]?.input_device ?? ""}
                    onChange={(e) =>
                      onSetChannelInputDevice("mic", e.target.value || null)
                    }
                  >
                    <option value="">Auto-Detect Physical Microphone</option>
                    {devices.inputs.map((d) => (
                      <option key={d.name} value={d.name}>
                        {d.is_virtual ? "[Virtual] " : ""}
                        {d.name} ({d.sample_rate} Hz)
                      </option>
                    ))}
                  </select>
                </div>

                {/* Collapsible Advanced External Channel Inputs */}
                <div className="settings-card compact">
                  <button
                    className="settings-accordion-btn"
                    onClick={() => setShowAdvancedInputs((v) => !v)}
                  >
                    <span style={{ display: "flex", alignItems: "center", gap: 6 }}>
                      {showAdvancedInputs ? (
                        <ChevronDown size={13} />
                      ) : (
                        <ChevronRight size={13} />
                      )}
                      Advanced: External Channel Inputs (Line-In / Capture Card / Virtual Cables)
                    </span>
                    <span style={{ fontSize: 10, color: "var(--text-muted)" }}>
                      {preset.native_virtual_speakers
                        ? "Handled automatically by Native Virtual Speakers"
                        : "Adaptive ASRC"}
                    </span>
                  </button>

                  {showAdvancedInputs && (
                    <div className="settings-4col" style={{ marginTop: 8 }}>
                      {APP_CHANNELS.map((id, idx) => {
                        const ch = preset.channels[idx];
                        const col = channelColor(id);
                        return (
                          <div key={id} className="settings-subcard">
                            <span style={{ fontWeight: 700, fontSize: 11, color: col }}>
                              {CHANNEL_META[id].label} IN
                            </span>
                            <select
                              value={ch.input_device ?? ""}
                              onChange={(e) =>
                                onSetChannelInputDevice(id, e.target.value || null)
                              }
                              style={{ fontSize: 11 }}
                            >
                              <option value="">None / App Mix</option>
                              {devices.inputs.map((d) => (
                                <option key={d.name} value={d.name}>
                                  {d.is_virtual ? "[Virtual] " : ""}
                                  {d.name}
                                </option>
                              ))}
                            </select>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>
              </div>
            )}

            {/* ==================== TAB 3: VIRTUAL SPEAKERS ==================== */}
            {activeTab === "virtual" && (
              <div className="settings-pane">
                <div className="settings-pane-head">
                  <div>
                    <div className="settings-pane-title">AudioMix Native Virtual Speakers</div>
                    <div className="settings-pane-sub">
                      4 built-in playback-only virtual USB speakers (~10 ms direct-to-DSP, zero fake microphones) giving every channel its own live 10-band EQ, Bass Boost, Stereo Width, Compressor &amp; Limiter.
                    </div>
                  </div>
                </div>

                {/* Native Speakers Hero Status Card */}
                <div
                  className="settings-card"
                  style={{
                    borderColor: preset.native_virtual_speakers
                      ? "rgba(52, 211, 153, 0.55)"
                      : "var(--border-subtle)",
                  }}
                >
                  <div className="dsp-module-header" style={{ flexWrap: "wrap", gap: 8 }}>
                    <div style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
                      <Speaker
                        size={14}
                        color={
                          preset.native_virtual_speakers
                            ? "#34d399"
                            : "var(--accent-personal)"
                        }
                      />
                      <span style={{ fontWeight: 700, fontSize: 12 }}>
                        4-Channel Direct-to-DSP Engine
                      </span>
                      <span
                        className={`status-badge ${native.usbip_installed ? "ok" : "warn"}`}
                      >
                        {native.usbip_installed
                          ? `usbip-win2 Ready (${attachedCount}/4 attached)`
                          : "1-Time Driver Setup Required"}
                      </span>
                      {native.usbip_installed &&
                        !preset.native_virtual_speakers &&
                        attachedCount < 4 && (
                          <span
                            className={`status-badge ${native.is_elevated ? "ok" : "warn"}`}
                          >
                            {native.is_elevated ? (
                              <>
                                <ShieldCheck size={10} /> Admin Ready
                              </>
                            ) : (
                              <>
                                <ShieldAlert size={10} /> Run as Admin to Attach
                              </>
                            )}
                          </span>
                        )}
                    </div>

                    <button
                      className={`btn small ${preset.native_virtual_speakers ? "active" : ""}`}
                      onClick={onToggleNativeVirtualSpeakers}
                      disabled={
                        !preset.native_virtual_speakers && !native.usbip_installed
                      }
                    >
                      <Power size={11} />{" "}
                      {preset.native_virtual_speakers
                        ? "Native Speakers: ON"
                        : "Enable Native Speakers (4-Ch)"}
                    </button>
                  </div>

                  {/* 4-Channel Live Speaker Status Tiles */}
                  <div className="settings-4col">
                    {APP_CHANNELS.map((chId, i) => {
                      const isAttached = Boolean(native.attached_mask[i]);
                      const sink = preset.channel_virtual_sinks?.[i];
                      const col = channelColor(chId);
                      return (
                        <div
                          key={chId}
                          className="virtual-ch-tile"
                          style={{
                            borderColor: isAttached ? `${col}77` : "var(--border-subtle)",
                            background: isAttached ? `${col}12` : "var(--bg-well)",
                          }}
                        >
                          <div className="virtual-ch-tile-top">
                            <span style={{ fontWeight: 700, fontSize: 11, color: col }}>
                              {CHANNEL_META[chId].label}
                            </span>
                            <span
                              className={`status-dot ${isAttached ? "" : "warn"}`}
                              style={{ opacity: isAttached ? 1 : 0.28 }}
                            />
                          </div>
                          <div className="virtual-ch-tile-sub">
                            {sink ?? `AudioMix - ${CHANNEL_META[chId].label}`}
                          </div>
                          <div className="virtual-ch-tile-state">
                            {isAttached ? "Live 48 kHz DSP" : "Detached"}
                          </div>
                        </div>
                      );
                    })}
                  </div>

                  {native.last_error && (
                    <div className="settings-error-box">{native.last_error}</div>
                  )}

                  {!native.usbip_installed ? (
                    <div className="settings-onboarding-box">
                      <div style={{ fontWeight: 700, color: "var(--text-primary)", fontSize: 11.5 }}>
                        1-Time Free Driver Setup (usbip-win2)
                      </div>
                      <div>
                        <b>1.</b> Install the official signed <b>usbip-win2</b> USB bus driver so Windows&apos; built-in <code>usbaudio.sys</code> can host AudioMix&apos;s 4 virtual speakers.
                      </div>
                      <div style={{ display: "flex", flexWrap: "wrap", gap: 6, alignItems: "center" }}>
                        {installerFileName && (
                          <button
                            className="btn small active"
                            onClick={onLaunchUsbipInstaller}
                          >
                            <Download size={11} /> Run {installerFileName}
                          </button>
                        )}
                        <button
                          className={`btn small ${installerFileName ? "" : "active"}`}
                          onClick={onOpenUsbipDownload}
                        >
                          <ExternalLink size={11} /> Download usbip-win2 (GitHub Releases)
                        </button>
                      </div>
                      <div>
                        <b>2.</b> Complete the installer (reboot if prompted) and click <b>Refresh</b>.
                      </div>
                      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                        <span>
                          <b>3.</b> Run AudioMix as Administrator once, or optionally install the elevated Boot Task under <b>System &amp; Import</b> for automatic zero-UAC startup.
                        </span>
                        <button
                          className="btn small"
                          onClick={() => setActiveTab("system")}
                          style={{ flexShrink: 0 }}
                        >
                          System &amp; Import
                        </button>
                      </div>
                    </div>
                  ) : !preset.native_virtual_speakers && !native.is_elevated ? (
                    <div className="settings-onboarding-box">
                      <div style={{ color: "#fbbf24", fontWeight: 700, display: "flex", alignItems: "center", gap: 5 }}>
                        <ShieldAlert size={12} /> Administrator rights required to attach virtual speakers
                      </div>
                      <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                        <span>
                          Relaunch AudioMix as Administrator, or install the optional elevated Boot Task in <b>System &amp; Import</b> for zero-UAC auto-start on login.
                        </span>
                        <button
                          className="btn small active"
                          onClick={() => void handleRunInstallBootTask()}
                          disabled={installingBootTask}
                          style={{ flexShrink: 0 }}
                        >
                          {installingBootTask ? (
                            <Loader2 size={11} className="spin-icon" />
                          ) : (
                            <ShieldCheck size={11} />
                          )}
                          {installingBootTask ? "Installing..." : "Install Boot Task"}
                        </button>
                      </div>
                    </div>
                  ) : (
                    <div className="settings-info-strip">
                      <span>
                        {preset.native_virtual_speakers ? (
                          <>
                            <b>Active:</b> All 4 channels run live Rust DSP. Quitting AudioMix automatically detaches virtual speakers and restores your physical speakers.
                          </>
                        ) : (
                          <>
                            <b>Ready:</b> Click <b>Enable Native Speakers (4-Ch)</b> above to attach all 4 channels now.
                          </>
                        )}
                      </span>
                    </div>
                  )}
                </div>

                {/* External Virtual Cable Fallback */}
                {(devices.virtual_cables.length > 0 ||
                  (preset.virtual_dsp_mode && !preset.native_virtual_speakers)) && (
                  <div
                    className="settings-card"
                    style={{
                      borderColor:
                        preset.virtual_dsp_mode && !preset.native_virtual_speakers
                          ? "rgba(52, 211, 153, 0.55)"
                          : "var(--border-subtle)",
                    }}
                  >
                    <div className="dsp-module-header">
                      <span style={{ display: "flex", alignItems: "center", gap: 6 }}>
                        <Waves size={13} color="var(--accent-personal)" />
                        External Virtual Cable Mode ({devices.virtual_cables.length} detected)
                      </span>
                      <button
                        className={`btn small ${
                          preset.virtual_dsp_mode && !preset.native_virtual_speakers
                            ? "active"
                            : ""
                        }`}
                        onClick={onToggleVirtualDspMode}
                        disabled={
                          !preset.virtual_dsp_mode && devices.virtual_cables.length === 0
                        }
                      >
                        <Power size={10} />{" "}
                        {preset.virtual_dsp_mode && !preset.native_virtual_speakers
                          ? "External Cables: ON"
                          : `Use External Cables (${devices.virtual_cables.length})`}
                      </button>
                    </div>
                    <div className="settings-card-hint">
                      Detected: {devices.virtual_cables.map((c) => c.label).join(", ")}
                    </div>
                  </div>
                )}
              </div>
            )}

            {/* ==================== TAB 4: CONTROLS & HUD ==================== */}
            {activeTab === "automation" && (
              <div className="settings-pane">
                <div className="settings-pane-head">
                  <div>
                    <div className="settings-pane-title">Controls, HUD &amp; Automation</div>
                    <div className="settings-pane-sub">
                      Configure global hotkeys, Push-to-Mute/Talk, in-game OSD toasts, audio chimes, and voice auto-ducking.
                    </div>
                  </div>
                </div>

                {/* Global HUD Hotkey Recorder + Quick Presets */}
                <div className="settings-card">
                  <div className="dsp-module-header" style={{ flexWrap: "wrap", gap: 8 }}>
                    <span className="settings-card-label">
                      <Keyboard size={13} color="var(--accent-personal)" />
                      GAME BAR HUD SHORTCUT (GLOBAL WINDOWS HOTKEY)
                    </span>
                    <HotkeyRecorder
                      value={currentHotkey}
                      onChange={onSetOverlayHotkey}
                      placeholder="Click to record"
                    />
                  </div>
                  <div className="settings-card-hint">
                    Click the recorder above and press any key combo (including <code>F1–F24</code>, Numpad, or modifiers), or pick a quick preset below. Press from any game or the tray to summon AudioMix HUD.
                  </div>
                  <div className="hotkey-grid">
                    {HOTKEY_CHOICES.map((opt) => {
                      const selected =
                        currentHotkey.toLowerCase() === opt.value.toLowerCase();
                      return (
                        <button
                          key={opt.value}
                          className={`hotkey-cap-btn ${selected ? "active" : ""}`}
                          onClick={() => onSetOverlayHotkey(opt.value)}
                        >
                          <span className="hotkey-cap-text">{opt.label}</span>
                          {opt.hint && (
                            <span className="hotkey-cap-hint">{opt.hint}</span>
                          )}
                        </button>
                      );
                    })}
                  </div>
                </div>

                {/* Extra Global In-Game Hotkeys (Custom Key-Capture Recorders) */}
                <div className="settings-card">
                  <div className="dsp-module-header">
                    <span className="settings-card-label">
                      <Keyboard size={13} color="#34d399" />
                      IN-GAME GLOBAL HOTKEYS (ZERO-CPU WIN32)
                    </span>
                    <span style={{ fontSize: 10, color: "var(--text-muted)" }}>
                      Click any slot &amp; press keys · Esc cancels
                    </span>
                  </div>
                  <div className="extra-hotkeys-list">
                    {EXTRA_HOTKEY_ROWS.map((row) => {
                      const rawVal = preset.extra_hotkeys?.[row.action] ?? "";
                      const curVal = rawVal.trim() === "" ? "None" : rawVal;
                      return (
                        <div key={row.action} className="extra-hotkey-row">
                          <div className="extra-hotkey-info">
                            <span className="extra-hotkey-name">{row.label}</span>
                            <span className="extra-hotkey-desc">{row.desc}</span>
                          </div>
                          <HotkeyRecorder
                            value={curVal}
                            onChange={(spec) => onSetExtraHotkey(row.action, spec)}
                            placeholder="Click to record"
                          />
                        </div>
                      );
                    })}
                  </div>
                </div>

                {/* Push-to-Mute / Push-to-Talk (Mic Hold Key) */}
                <div
                  className="settings-card"
                  style={{
                    borderColor:
                      pushTo.mode !== "off"
                        ? `${channelColor("mic")}88`
                        : "var(--border-subtle)",
                  }}
                >
                  <div className="dsp-module-header" style={{ flexWrap: "wrap", gap: 8 }}>
                    <span className="settings-card-label">
                      <Mic size={13} color={channelColor("mic")} />
                      PUSH-TO-MUTE / PUSH-TO-TALK (MIC HOLD KEY)
                    </span>
                    <div className="ptt-mode-pills">
                      {(
                        [
                          { id: "off", label: "Off" },
                          { id: "push_to_mute", label: "Push-to-Mute" },
                          { id: "push_to_talk", label: "Push-to-Talk" },
                        ] as { id: PushToMode; label: string }[]
                      ).map((opt) => {
                        const active = pushTo.mode === opt.id;
                        return (
                          <button
                            key={opt.id}
                            className={`ptt-mode-btn ${active ? "active" : ""}`}
                            onClick={() =>
                              onSetPushTo({ ...pushTo, mode: opt.id })
                            }
                          >
                            {opt.label}
                          </button>
                        );
                      })}
                    </div>
                  </div>

                  <div className="settings-card-hint">
                    {pushTo.mode === "push_to_mute" ? (
                      <>
                        Hold <b>{pushTo.key || "your trigger key"}</b> to temporarily mute your hardware mic + SteelSeries Alias LED (great for coughing or talking in the room), then release to go live again.
                      </>
                    ) : pushTo.mode === "push_to_talk" ? (
                      <>
                        Mic stays muted while idle; hold <b>{pushTo.key || "your trigger key"}</b> to unmute and speak, then release to auto-mute again.
                      </>
                    ) : (
                      <>
                        Hold any keyboard key or side mouse button (<code>Mouse4</code> / <code>Mouse5</code> / <code>CapsLock</code>) to temporarily mute or talk — zero game input hooks, sleeps at 0% CPU when Off.
                      </>
                    )}
                  </div>

                  <div className="extra-hotkey-row">
                    <div className="extra-hotkey-info">
                      <span className="extra-hotkey-name">Hold Trigger Key / Mouse Button</span>
                      <span className="extra-hotkey-desc">
                        Click and press any single key, RightCtrl, or Mouse4 / Mouse5
                      </span>
                    </div>
                    <HotkeyRecorder
                      value={pushTo.key}
                      allowSingleKeyAndMouse={true}
                      placeholder="Click & press key…"
                      onChange={(keySpec) =>
                        onSetPushTo({
                          ...pushTo,
                          key: keySpec === "None" ? "" : keySpec,
                        })
                      }
                    />
                  </div>

                  <div className="ptt-quick-row">
                    <span className="ptt-quick-label">Quick pick:</span>
                    {PUSH_TO_QUICK_KEYS.map((k) => {
                      const sel = pushTo.key.toLowerCase() === k.toLowerCase();
                      return (
                        <button
                          key={k}
                          className={`filter-pill ${sel ? "active" : ""}`}
                          onClick={() => onSetPushTo({ ...pushTo, key: k })}
                        >
                          {k}
                        </button>
                      );
                    })}
                  </div>

                  <div className="param-row" style={{ marginTop: 2 }}>
                    <div className="param-label">
                      <span>Release Delay (Tail Hold)</span>
                      <span>{pushTo.release_delay_ms} ms</span>
                    </div>
                    <input
                      type="range"
                      min={0}
                      max={800}
                      step={25}
                      value={pushTo.release_delay_ms}
                      onChange={(e) =>
                        onSetPushTo({
                          ...pushTo,
                          release_delay_ms: parseInt(e.target.value, 10),
                        })
                      }
                      title="Extra hold time after releasing the key so your last syllable or cough never clips"
                    />
                  </div>
                </div>

                {/* Click-Through Hotkey OSD Toasts */}
                <div
                  className="settings-card"
                  style={{
                    borderColor: osd.enabled
                      ? "var(--accent-personal-border)"
                      : "var(--border-subtle)",
                  }}
                >
                  <div className="dsp-module-header">
                    <span className="settings-card-label">
                      <Monitor size={13} color="var(--accent-personal)" />
                      HOTKEY OSD TOASTS (CLICK-THROUGH)
                    </span>
                    <div style={{ display: "flex", gap: 6 }}>
                      <button
                        className="btn small"
                        onClick={onPreviewOsdToast}
                        title="Preview the corner OSD toast on your active monitor"
                      >
                        Test Toast
                      </button>
                      <button
                        className={`btn small ${osd.enabled ? "active" : ""}`}
                        onClick={() => onSetOsdConfig({ ...osd, enabled: !osd.enabled })}
                      >
                        <Power size={10} /> {osd.enabled ? "ON" : "OFF"}
                      </button>
                    </div>
                  </div>

                  <div className="settings-card-hint">
                    Shows a tiny click-through corner pill over games when global hotkeys, Push-to-Talk, output switches, or profiles fire — never steals focus or blocks mouse clicks.
                  </div>

                  <div className="ptt-quick-row">
                    <span className="ptt-quick-label">Corner:</span>
                    {(
                      [
                        { id: "top_right", label: "Top-Right" },
                        { id: "top_left", label: "Top-Left" },
                        { id: "top_center", label: "Top-Center" },
                        { id: "bottom_right", label: "Bottom-Right" },
                        { id: "bottom_left", label: "Bottom-Left" },
                      ] as { id: OsdPosition; label: string }[]
                    ).map((pos) => (
                      <button
                        key={pos.id}
                        className={`filter-pill ${osd.position === pos.id ? "active" : ""}`}
                        onClick={() => onSetOsdConfig({ ...osd, position: pos.id })}
                      >
                        {pos.label}
                      </button>
                    ))}
                  </div>

                  <div className="param-row" style={{ marginTop: 2 }}>
                    <div className="param-label">
                      <span>Visible Duration</span>
                      <span>{(osd.duration_ms / 1000).toFixed(1)} s</span>
                    </div>
                    <input
                      type="range"
                      min={800}
                      max={4000}
                      step={200}
                      value={osd.duration_ms}
                      onChange={(e) =>
                        onSetOsdConfig({
                          ...osd,
                          duration_ms: parseInt(e.target.value, 10),
                        })
                      }
                    />
                  </div>
                </div>

                {/* Synthesized RT Audio Chimes */}
                <div
                  className="settings-card"
                  style={{
                    borderColor: chimes.enabled
                      ? "rgba(52, 211, 153, 0.45)"
                      : "var(--border-subtle)",
                  }}
                >
                  <div className="dsp-module-header">
                    <span className="settings-card-label">
                      <Bell size={13} color="#34d399" />
                      SYNTHESIZED AUDIO CHIMES (PERSONAL ONLY)
                    </span>
                    <div style={{ display: "flex", gap: 6 }}>
                      <button
                        className="btn small"
                        onClick={() => onPreviewChime("mute_off")}
                        title="Play a test chime in your headphones (never sent to Stream Mix)"
                      >
                        Test Chime
                      </button>
                      <button
                        className={`btn small ${chimes.enabled ? "active" : ""}`}
                        onClick={() =>
                          onSetChimeConfig({ ...chimes, enabled: !chimes.enabled })
                        }
                      >
                        <Power size={10} /> {chimes.enabled ? "ON" : "OFF"}
                      </button>
                    </div>
                  </div>

                  <div className="settings-card-hint">
                    Subtle zero-file real-time blips mixed into your headphones only (never audible on Stream Mix / OBS) so you hear instant confirmation when muting or switching outputs in full-screen games.
                  </div>

                  <div className="ptt-quick-row">
                    <span className="ptt-quick-label">Play on:</span>
                    <button
                      className={`toggle-chip ${chimes.on_mic_mute ? "active" : ""}`}
                      onClick={() =>
                        onSetChimeConfig({
                          ...chimes,
                          on_mic_mute: !chimes.on_mic_mute,
                        })
                      }
                    >
                      {chimes.on_mic_mute && <Check size={10} />} Mic Mute &amp; PTT
                    </button>
                    <button
                      className={`toggle-chip ${chimes.on_output_switch ? "active" : ""}`}
                      onClick={() =>
                        onSetChimeConfig({
                          ...chimes,
                          on_output_switch: !chimes.on_output_switch,
                        })
                      }
                    >
                      {chimes.on_output_switch && <Check size={10} />} Output Switch &amp; ChatMix
                    </button>
                    <button
                      className={`toggle-chip ${chimes.on_profile_change ? "active" : ""}`}
                      onClick={() =>
                        onSetChimeConfig({
                          ...chimes,
                          on_profile_change: !chimes.on_profile_change,
                        })
                      }
                    >
                      {chimes.on_profile_change && <Check size={10} />} Profile Load
                    </button>
                  </div>

                  <div className="param-row" style={{ marginTop: 2 }}>
                    <div className="param-label">
                      <span>Chime Volume</span>
                      <span>{Math.round(chimes.volume * 100)}%</span>
                    </div>
                    <input
                      type="range"
                      min={0.05}
                      max={1}
                      step={0.05}
                      value={chimes.volume}
                      onChange={(e) =>
                        onSetChimeConfig({
                          ...chimes,
                          volume: parseFloat(e.target.value),
                        })
                      }
                    />
                  </div>
                </div>

                {/* Auto-Ducking (Voice Priority) */}
                <div
                  className="settings-card"
                  style={{
                    borderColor: duck.enabled
                      ? "var(--accent-personal-border)"
                      : "var(--border-subtle)",
                  }}
                >
                  <div className="dsp-module-header">
                    <span className="settings-card-label">
                      <AudioLines size={13} color="var(--accent-personal)" />
                      AUTO-DUCKING (VOICE PRIORITY)
                    </span>
                    <button
                      className={`btn small ${duck.enabled ? "active" : ""}`}
                      onClick={() => onSetDucking({ ...duck, enabled: !duck.enabled })}
                    >
                      <Power size={10} /> {duck.enabled ? "ON" : "OFF"}
                    </button>
                  </div>

                  <div className="duck-toggle-groups">
                    <div className="duck-toggle-group">
                      <span className="duck-group-label">When voice is active on:</span>
                      <div style={{ display: "flex", gap: 6 }}>
                        <button
                          className={`toggle-chip ${duck.trigger_chat ? "active" : ""}`}
                          style={
                            duck.trigger_chat
                              ? {
                                  borderColor: channelColor("chat"),
                                  color: channelColor("chat"),
                                  background: `${channelColor("chat")}20`,
                                }
                              : undefined
                          }
                          onClick={() =>
                            onSetDucking({ ...duck, trigger_chat: !duck.trigger_chat })
                          }
                        >
                          {duck.trigger_chat && <Check size={10} />} CHAT
                        </button>
                        <button
                          className={`toggle-chip ${duck.trigger_mic ? "active" : ""}`}
                          style={
                            duck.trigger_mic
                              ? {
                                  borderColor: channelColor("mic"),
                                  color: channelColor("mic"),
                                  background: `${channelColor("mic")}20`,
                                }
                              : undefined
                          }
                          onClick={() =>
                            onSetDucking({ ...duck, trigger_mic: !duck.trigger_mic })
                          }
                        >
                          {duck.trigger_mic && <Check size={10} />} MIC
                        </button>
                      </div>
                    </div>

                    <div className="duck-toggle-group">
                      <span className="duck-group-label">Smoothly lower volume on:</span>
                      <div style={{ display: "flex", gap: 6 }}>
                        <button
                          className={`toggle-chip ${duck.target_media ? "active" : ""}`}
                          style={
                            duck.target_media
                              ? {
                                  borderColor: channelColor("media"),
                                  color: channelColor("media"),
                                  background: `${channelColor("media")}20`,
                                }
                              : undefined
                          }
                          onClick={() =>
                            onSetDucking({ ...duck, target_media: !duck.target_media })
                          }
                        >
                          {duck.target_media && <Check size={10} />} MEDIA
                        </button>
                        <button
                          className={`toggle-chip ${duck.target_game ? "active" : ""}`}
                          style={
                            duck.target_game
                              ? {
                                  borderColor: channelColor("game"),
                                  color: channelColor("game"),
                                  background: `${channelColor("game")}20`,
                                }
                              : undefined
                          }
                          onClick={() =>
                            onSetDucking({ ...duck, target_game: !duck.target_game })
                          }
                        >
                          {duck.target_game && <Check size={10} />} GAME
                        </button>
                      </div>
                    </div>
                  </div>

                  <div className="settings-2col">
                    <div className="param-row">
                      <div className="param-label">
                        <span>Voice Threshold</span>
                        <span>{duck.threshold_db.toFixed(0)} dBFS</span>
                      </div>
                      <input
                        type="range"
                        min={-54}
                        max={-12}
                        step={1}
                        value={duck.threshold_db}
                        onChange={(e) =>
                          onSetDucking({
                            ...duck,
                            threshold_db: parseFloat(e.target.value),
                          })
                        }
                      />
                    </div>
                    <div className="param-row">
                      <div className="param-label">
                        <span>Duck Reduction</span>
                        <span>{duck.reduction_db.toFixed(0)} dB</span>
                      </div>
                      <input
                        type="range"
                        min={-24}
                        max={-3}
                        step={1}
                        value={duck.reduction_db}
                        onChange={(e) =>
                          onSetDucking({
                            ...duck,
                            reduction_db: parseFloat(e.target.value),
                          })
                        }
                      />
                    </div>
                    <div className="param-row">
                      <div className="param-label">
                        <span>Ping Filter (Min Duration)</span>
                        <span>{(duck.min_trigger_ms ?? 150).toFixed(0)} ms</span>
                      </div>
                      <input
                        type="range"
                        min={0}
                        max={500}
                        step={25}
                        value={duck.min_trigger_ms ?? 150}
                        onChange={(e) =>
                          onSetDucking({
                            ...duck,
                            min_trigger_ms: parseFloat(e.target.value),
                          })
                        }
                        title="Ignores brief notification chimes shorter than this duration"
                      />
                    </div>
                    <div className="param-row">
                      <div className="param-label">
                        <span>Hold / Release Tail</span>
                        <span>{duck.release_ms.toFixed(0)} ms</span>
                      </div>
                      <input
                        type="range"
                        min={150}
                        max={2000}
                        step={50}
                        value={duck.release_ms}
                        onChange={(e) =>
                          onSetDucking({
                            ...duck,
                            release_ms: parseFloat(e.target.value),
                          })
                        }
                      />
                    </div>
                  </div>
                </div>
              </div>
            )}

            {/* ==================== TAB 5: APPEARANCE ==================== */}
            {activeTab === "appearance" && (() => {
              const INITIAL_THEME_COUNT = 6;
              let visibleThemes = showAllThemes
                ? THEMES
                : THEMES.slice(0, INITIAL_THEME_COUNT);
              if (
                !showAllThemes &&
                !visibleThemes.some((t) => t.id === theme)
              ) {
                const activeOpt = THEMES.find((t) => t.id === theme);
                if (activeOpt) {
                  visibleThemes = [
                    activeOpt,
                    ...THEMES.filter((t) => t.id !== theme).slice(
                      0,
                      INITIAL_THEME_COUNT - 1
                    ),
                  ];
                }
              }
              const hiddenThemeCount = Math.max(
                0,
                THEMES.length - INITIAL_THEME_COUNT
              );
              return (
                <div className="settings-pane">
                  <div className="settings-pane-head">
                    <div>
                      <div className="settings-pane-title">Console Themes &amp; Custom Colors</div>
                      <div className="settings-pane-sub">
                        Switch between {THEMES.length} curated studio themes or customize your UI accent and individual channel strip colors live.
                      </div>
                    </div>
                  </div>

                  {/* Theme Visual Swatch Grid (collapsed to 2 rows by default) */}
                  <div className="theme-card-grid">
                    {visibleThemes.map((t) => {
                      const isSelected = t.id === theme;
                      return (
                        <button
                          key={t.id}
                          className={`theme-card ${isSelected ? "selected" : ""}`}
                          onClick={() => onChangeTheme(t.id)}
                        >
                          <div className="theme-card-preview">
                            {t.swatches.map((hex, i) => (
                              <span
                                key={i}
                                className="theme-card-bar"
                                style={{ background: hex }}
                              />
                            ))}
                          </div>
                          <div className="theme-card-body">
                            <div className="theme-card-title">
                              <span>{t.name}</span>
                              {isSelected && <Check size={12} color="var(--accent-personal)" />}
                            </div>
                            <div className="theme-card-desc">{t.description}</div>
                          </div>
                        </button>
                      );
                    })}
                  </div>

                  {hiddenThemeCount > 0 && (
                    <button
                      type="button"
                      className="theme-show-more-btn"
                      onClick={() => setShowAllThemes((v) => !v)}
                    >
                      {showAllThemes ? (
                        <>
                          <ChevronUp size={13} />
                          <span>Show Fewer Themes</span>
                        </>
                      ) : (
                        <>
                          <ChevronDown size={13} />
                          <span>Show More Themes ({hiddenThemeCount} more)</span>
                        </>
                      )}
                    </button>
                  )}

                {/* Custom Accent & Per-Channel Color Overrides */}
                <div className="settings-card">
                  <div className="dsp-module-header">
                    <span className="settings-card-label">
                      <Palette size={13} color="var(--accent-personal)" />
                      CUSTOM ACCENT &amp; CHANNEL STRIP COLORS
                    </span>
                    {(customColors.accent ||
                      Object.keys(customColors.channels).length > 0) && (
                      <button
                        className="btn small"
                        onClick={() =>
                          onChangeCustomColors({ accent: null, channels: {} })
                        }
                      >
                        <RotateCcw size={10} /> Reset to Theme Defaults
                      </button>
                    )}
                  </div>

                  <div className="custom-color-bar">
                    <label className="custom-color-tile">
                      <input
                        type="color"
                        value={customColors.accent ?? "#38bdf8"}
                        onChange={(e) =>
                          onChangeCustomColors({
                            ...customColors,
                            accent: e.target.value,
                          })
                        }
                      />
                      <div>
                        <div className="custom-color-name">UI ACCENT</div>
                        <div className="custom-color-hex">
                          {customColors.accent ?? "Theme"}
                        </div>
                      </div>
                    </label>

                    {CHANNEL_ORDER.map((chId) => {
                      const resolved = channelColor(chId);
                      return (
                        <label
                          key={chId}
                          className="custom-color-tile"
                          title={`Customize ${CHANNEL_META[chId].label} strip, meter & EQ color`}
                        >
                          <input
                            type="color"
                            value={resolved}
                            onChange={(e) =>
                              onChangeCustomColors({
                                ...customColors,
                                channels: {
                                  ...customColors.channels,
                                  [chId]: e.target.value,
                                },
                              })
                            }
                          />
                          <div>
                            <div
                              className="custom-color-name"
                              style={{ color: resolved }}
                            >
                              {CHANNEL_META[chId].label}
                            </div>
                            <div className="custom-color-hex">{resolved}</div>
                          </div>
                        </label>
                      );
                    })}
                  </div>
                </div>
              </div>
              );
            })()}

            {/* ==================== TAB 6: SYSTEM & IMPORT ==================== */}
            {activeTab === "system" && (
              <div className="settings-pane">
                <div className="settings-pane-head">
                  <div>
                    <div className="settings-pane-title">Startup, Importers, Backup &amp; Tools</div>
                    <div className="settings-pane-sub">
                      Manage Windows login startup, SteelSeries GG migration, full settings backups, and diagnostic utilities.
                    </div>
                  </div>
                </div>

                {/* Windows Boot Startup Card */}
                <div className="settings-card">
                  <div className="dsp-module-header">
                    <div>
                      <div className="settings-card-label">
                        <Power
                          size={13}
                          color={autostartEnabled ? "#34d399" : "var(--text-muted)"}
                        />
                        LAUNCH AUDIOMIX ON WINDOWS BOOT
                      </div>
                      <div className="settings-card-hint" style={{ marginTop: 2 }}>
                        Starts silently minimized in the system tray on login so your 4 virtual speakers, routing, EQ, and keyboard volume sync are ready automatically.
                      </div>
                    </div>
                    <div style={{ display: "flex", gap: 6, flexShrink: 0 }}>
                      <button
                        className="btn small"
                        onClick={() => void handleRunInstallBootTask()}
                        disabled={installingBootTask}
                        title="Optional: registers an elevated Windows Scheduled Task so AudioMix starts on login with zero UAC prompts and auto-attaches Native Virtual Speakers"
                      >
                        {installingBootTask ? (
                          <Loader2 size={11} className="spin-icon" />
                        ) : (
                          <ShieldCheck size={11} />
                        )}
                        {installingBootTask ? "Installing..." : "Install Admin Boot Task"}
                      </button>
                      <button
                        className={`btn small ${autostartEnabled ? "active" : ""}`}
                        onClick={onToggleAutostart}
                      >
                        <Power size={11} /> Boot: {autostartEnabled ? "ON" : "OFF"}
                      </button>
                    </div>
                  </div>
                </div>

                {/* SteelSeries GG Importer + Full Backup */}
                <div className="device-grid">
                  <div className="settings-card">
                    <div className="settings-card-label" style={{ color: "#fdba74" }}>
                      <Sparkles size={13} color="#fb923c" />
                      STEELSERIES GG SONAR IMPORTER
                    </div>
                    <div className="settings-card-hint">
                      Read-only import of your active Sonar EQ curves, volumes, devices, or browse 400+ built-in Sonar game &amp; voice presets.
                    </div>
                    <div style={{ marginTop: 4 }}>
                      <button
                        className="btn small"
                        onClick={() => {
                          onClose();
                          onOpenSonarImport();
                        }}
                        style={{
                          borderColor: "rgba(251, 146, 60, 0.5)",
                          color: "#fed7aa",
                        }}
                      >
                        <Sparkles size={11} color="#fb923c" /> Open GG Sonar Importer
                      </button>
                    </div>
                  </div>

                  <div className="settings-card">
                    <div className="settings-card-label">
                      <Download size={13} color="var(--accent-personal)" />
                      FULL SETTINGS BACKUP &amp; RESTORE
                    </div>
                    <div className="settings-card-hint">
                      Save or restore your active mix, all user presets, app routes, hidden apps, ducking rules, HUD shortcut, theme &amp; custom colors in one file.
                    </div>
                    <div style={{ display: "flex", gap: 6, marginTop: 4 }}>
                      <button className="btn small" onClick={onExportFullBackup}>
                        <Download size={11} /> Export Backup
                      </button>
                      <button
                        className="btn small active"
                        onClick={() => {
                          if (isTauriRuntime()) {
                            void mixerApi
                              .pickJsonFile("Restore AudioMix Full Backup (.json)")
                              .then((json) => {
                                if (json) onImportFullBackup(json);
                              })
                              .catch((err) => {
                                console.error("Failed to read backup file:", err);
                              });
                          } else {
                            backupInputRef.current?.click();
                          }
                        }}
                      >
                        <Upload size={11} /> Restore Backup
                      </button>
                      <input
                        ref={backupInputRef}
                        type="file"
                        accept=".json,application/json"
                        style={{ display: "none" }}
                        onChange={handleBackupFile}
                      />
                    </div>
                  </div>
                </div>

                {/* DSP Test Signal Generator */}
                <div className="settings-card">
                  <div className="dsp-module-header">
                    <div>
                      <div className="settings-card-label">
                        <Waves size={13} color="var(--accent-personal)" />
                        CHANNEL TEST SIGNAL GENERATOR
                      </div>
                      <div className="settings-card-hint" style={{ marginTop: 2 }}>
                        Reveals the <code>Gen:</code> dropdown (440 Hz, Pink Noise, Chord) on channel strip headers to audition EQ, Gate, Compressor &amp; Limiter.
                      </div>
                    </div>
                    <button
                      className={`btn small ${preset.show_test_gen ? "active" : ""}`}
                      onClick={onToggleShowTestGen}
                    >
                      <Waves size={11} /> Test Gen: {preset.show_test_gen ? "ON" : "OFF"}
                    </button>
                  </div>
                </div>

                {/* Uninstall AudioMix (with profile & driver retention choices) */}
                <div className="settings-card uninstall-card">
                  <div className="dsp-module-header">
                    <div>
                      <div className="settings-card-label" style={{ color: "#fb7185" }}>
                        <Trash2 size={13} color="#fb7185" />
                        UNINSTALL AUDIOMIX
                      </div>
                      <div className="settings-card-hint" style={{ marginTop: 2 }}>
                        Safely restores your physical speakers, detaches virtual speakers, removes startup tasks, and lets you keep your profiles &amp; presets.
                      </div>
                    </div>
                    {!uninstallOpen && (
                      <button
                        className="btn small uninstall-trigger-btn"
                        onClick={() => {
                          setUninstallKeepData(true);
                          setUninstallBackupFirst(false);
                          setUninstallRemoveDriver(false);
                          setUninstallOpen(true);
                        }}
                      >
                        <Trash2 size={11} /> Uninstall…
                      </button>
                    )}
                  </div>

                  {uninstallOpen && (
                    <div className="uninstall-confirm-box">
                      <label className="uninstall-check-row">
                        <input
                          type="checkbox"
                          checked={uninstallKeepData}
                          disabled={uninstalling}
                          onChange={(e) => setUninstallKeepData(e.target.checked)}
                        />
                        <div className="uninstall-check-text">
                          <span className="uninstall-check-title">
                            Keep my profiles, presets &amp; settings
                          </span>
                          <span className="uninstall-check-sub">
                            {uninstallKeepData
                              ? "Preserves custom presets, EQ curves, app routes, hotkeys, and themes so a future reinstall picks up right where you left off."
                              : "Clean wipe: permanently deletes all saved presets, routing rules, hotkeys, and theme preferences."}
                          </span>
                        </div>
                      </label>

                      <label className="uninstall-check-row">
                        <input
                          type="checkbox"
                          checked={uninstallBackupFirst}
                          disabled={uninstalling}
                          onChange={(e) => setUninstallBackupFirst(e.target.checked)}
                        />
                        <div className="uninstall-check-text">
                          <span className="uninstall-check-title">
                            Export a full backup (.json) before uninstalling
                          </span>
                          <span className="uninstall-check-sub">
                            Saves a portable copy of your entire setup first.
                          </span>
                        </div>
                      </label>

                      {native.usbip_installed && (
                        <label className="uninstall-check-row">
                          <input
                            type="checkbox"
                            checked={uninstallRemoveDriver}
                            disabled={uninstalling}
                            onChange={(e) => setUninstallRemoveDriver(e.target.checked)}
                          />
                          <div className="uninstall-check-text">
                            <span className="uninstall-check-title">
                              Also remove Virtual Speaker driver (usbip-win2)
                            </span>
                            <span className="uninstall-check-sub">
                              Leave unchecked if you use USB/IP with other apps.
                            </span>
                          </div>
                        </label>
                      )}

                      <div className="uninstall-actions-row">
                        <span className="uninstall-safe-note">
                          Physical speakers will be restored automatically before removal.
                        </span>
                        <div style={{ display: "flex", gap: 6 }}>
                          <button
                            className="btn small"
                            disabled={uninstalling}
                            onClick={() => setUninstallOpen(false)}
                          >
                            Cancel
                          </button>
                          <button
                            className="btn small uninstall-confirm-btn"
                            disabled={uninstalling}
                            onClick={async () => {
                              setUninstalling(true);
                              try {
                                if (uninstallBackupFirst) {
                                  const ok = await onExportFullBackup();
                                  if (!ok) {
                                    setUninstalling(false);
                                    return;
                                  }
                                }
                                await onUninstallAudioMix(
                                  uninstallKeepData,
                                  uninstallRemoveDriver
                                );
                              } finally {
                                setUninstalling(false);
                              }
                            }}
                          >
                            {uninstalling ? (
                              <>
                                <Loader2 size={11} className="spin-icon" /> Preparing…
                              </>
                            ) : (
                              <>
                                <Trash2 size={11} /> Confirm Uninstall
                              </>
                            )}
                          </button>
                        </div>
                      </div>
                    </div>
                  )}
                </div>
              </div>
            )}

            {/* ==================== TAB 7: ABOUT & DOCS ==================== */}
            {activeTab === "about" && (
              <div className="settings-pane">
                <div className="settings-pane-head">
                  <div>
                    <div className="settings-pane-title">About AudioMix &amp; Documentation</div>
                    <div className="settings-pane-sub">
                      Check for updates in one click and browse the complete AudioMix User Guide right inside the app.
                    </div>
                  </div>
                </div>

                {/* Version & Updates Hero Card */}
                <div className="settings-card">
                  <div className="about-hero-row">
                    <div style={{ display: "flex", alignItems: "center", gap: 9, minWidth: 0 }}>
                      <div className="settings-header-icon" style={{ width: 30, height: 30 }}>
                        <Sliders size={15} color="#ffffff" />
                      </div>
                      <div style={{ minWidth: 0 }}>
                        <div style={{ display: "flex", alignItems: "center", gap: 7 }}>
                          <span style={{ fontWeight: 700, fontSize: 13.5, color: "var(--text-primary)" }}>
                            AudioMix
                          </span>
                          <span className="status-badge ok">v{appVersion}</span>
                        </div>
                        <div className="settings-card-hint">
                          Lock-free Rust real-time DSP engine · Tauri v2 · Windows WASAPI
                        </div>
                      </div>
                    </div>

                    <div className="about-hero-actions">
                      <button
                        className="btn small active update-check-btn"
                        onClick={() => void handleCheckForUpdates()}
                        disabled={checkingUpdate || downloadingUpdate}
                      >
                        {checkingUpdate ? (
                          <Loader2 size={11} className="spin-icon" />
                        ) : (
                          <RefreshCw size={11} />
                        )}
                        {checkingUpdate ? "Checking..." : "Check for Updates"}
                      </button>
                      <button
                        className="btn small"
                        onClick={onOpenReleases}
                        style={{ flexShrink: 0 }}
                      >
                        <ExternalLink size={11} /> GitHub Releases
                      </button>
                    </div>
                  </div>

                  {/* Fixed-height status bar so checking/results/Install button never shift layout */}
                  <div
                    className={`update-status-box ${
                      updateError
                        ? "error"
                        : checkingUpdate
                          ? "info"
                          : updateInfo?.status === "update_available"
                            ? "available"
                            : updateInfo?.status === "up_to_date"
                              ? "ok"
                              : "idle"
                    }`}
                  >
                    <span className="update-status-text">
                      {updateError
                        ? updateError
                        : checkingUpdate
                          ? "Checking GitHub Releases for updates..."
                          : updateInfo
                            ? updateInfo.message
                            : "Click Check for Updates to check GitHub Releases."}
                    </span>
                    {!updateError &&
                      !checkingUpdate &&
                      updateInfo?.status === "update_available" &&
                      updateInfo.download_url && (
                        <button
                          className="btn small update-install-btn"
                          onClick={() => void handleDownloadAndInstallUpdate()}
                          disabled={downloadingUpdate}
                        >
                          {downloadingUpdate ? (
                            <Loader2 size={11} className="spin-icon" />
                          ) : (
                            <Download size={11} />
                          )}
                          {downloadingUpdate
                            ? "Downloading..."
                            : `Install v${updateInfo.latest_version}`}
                        </button>
                      )}
                  </div>
                </div>

                {/* Interactive In-App User Guide / Documentation */}
                <div className="settings-card">
                  <div className="dsp-module-header" style={{ flexWrap: "wrap", gap: 8 }}>
                    <span className="settings-card-label">
                      <BookOpen size={13} color="var(--accent-personal)" />
                      AUDIOMIX USER GUIDE &amp; DOCUMENTATION
                    </span>
                    <button
                      className="btn small"
                      onClick={() => {
                        const allOpen =
                          filteredDocs.length > 0 &&
                          filteredDocs.every((sec) => openDocIds[sec.id]);
                        const next: Record<string, boolean> = { ...openDocIds };
                        for (const sec of filteredDocs) next[sec.id] = !allOpen;
                        setOpenDocIds(next);
                      }}
                    >
                      {filteredDocs.length > 0 &&
                      filteredDocs.every((sec) => openDocIds[sec.id])
                        ? "Collapse All"
                        : "Expand All"}
                    </button>
                  </div>

                  {/* Search + Topic Filter Bar */}
                  <div className="docs-toolbar">
                    <div className="app-search-box" style={{ flex: 1, minWidth: 180 }}>
                      <Search size={12} color="var(--text-muted)" />
                      <input
                        type="text"
                        value={docSearch}
                        onChange={(e) => setDocSearch(e.target.value)}
                        placeholder="Search documentation (EQ, Spatial, Mic Test, Hotkeys, Discord...)"
                      />
                      {docSearch && (
                        <button
                          className="app-search-clear"
                          onClick={() => setDocSearch("")}
                          title="Clear search"
                        >
                          <X size={11} />
                        </button>
                      )}
                    </div>
                    <div className="filter-pill-row">
                      {DOC_CATEGORIES.map((cat) => (
                        <button
                          key={cat.id}
                          className={`filter-pill ${docCategory === cat.id ? "active" : ""}`}
                          onClick={() => setDocCategory(cat.id)}
                        >
                          {cat.label}
                        </button>
                      ))}
                    </div>
                  </div>

                  <div className="faq-list">
                    {filteredDocs.length === 0 ? (
                      <div className="eq-preset-empty">
                        No documentation sections match &ldquo;{docSearch}&rdquo;.
                      </div>
                    ) : (
                      filteredDocs.map((sec) => {
                        const isOpen =
                          docSearch.trim().length > 0 || Boolean(openDocIds[sec.id]);
                        return (
                          <div
                            key={sec.id}
                            className={`faq-item ${isOpen ? "open" : ""}`}
                          >
                            <button
                              className="faq-question-btn"
                              onClick={() => toggleDoc(sec.id)}
                            >
                              <div className="doc-section-head">
                                <span className="faq-question-text">{sec.title}</span>
                                {!isOpen && (
                                  <span className="doc-section-preview">{sec.summary}</span>
                                )}
                              </div>
                              {isOpen ? (
                                <ChevronDown size={13} style={{ flexShrink: 0 }} />
                              ) : (
                                <ChevronRight size={13} style={{ flexShrink: 0 }} />
                              )}
                            </button>
                            {isOpen && (
                              <div className="doc-section-body">
                                <p className="doc-summary">{sec.summary}</p>
                                <ul className="doc-points">
                                  {sec.points.map((pt) => (
                                    <li key={pt.label}>
                                      <strong>{pt.label}:</strong> {pt.detail}
                                    </li>
                                  ))}
                                </ul>
                                {sec.tip && (
                                  <div className="doc-tip-box">
                                    <strong>Tip:</strong> {sec.tip}
                                  </div>
                                )}
                              </div>
                            )}
                          </div>
                        );
                      })
                    )}
                  </div>
                </div>
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};

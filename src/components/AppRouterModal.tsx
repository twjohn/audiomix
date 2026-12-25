import React, { useRef, useState } from "react";
import {
  AudioLines,
  Cable,
  Check,
  Copy,
  Download,
  ExternalLink,
  Eye,
  EyeOff,
  Headphones,
  Keyboard,
  Link2,
  Power,
  Radio,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  Speaker,
  Unlink,
  Upload,
  Waves,
  X,
} from "lucide-react";
import {
  AppAudioSession,
  AudioDeviceList,
  BusId,
  CHANNEL_META,
  CHANNEL_ORDER,
  ChannelId,
  DuckingConfig,
  MixerPreset,
} from "../types/mixer";

interface AppRouterModalProps {
  preset: MixerPreset;
  devices: AudioDeviceList;
  sessions: AppAudioSession[];
  onClose: () => void;
  onRefresh: () => void;
  onAssignApp: (processName: string, channel: ChannelId | null) => void;
  onSetOutputDevice: (bus: BusId, device: string | null) => void;
  onSetChannelOutputDevice: (channel: ChannelId, device: string | null) => void;
  onToggleLinkOutputs: () => void;
  onSetChannelInputDevice: (channel: ChannelId, device: string | null) => void;
  onSetAppHidden: (processName: string, hidden: boolean) => void;
  onToggleShowTestGen: () => void;
  onSetDucking: (cfg: DuckingConfig) => void;
  onToggleVirtualDspMode: () => void;
  onToggleNativeVirtualSpeakers: () => void;
  onSetOverlayHotkey: (hotkey: string) => void;
  onOpenUsbipDownload: () => void;
  onLaunchUsbipInstaller: () => void;
  onExportFullBackup: () => void;
  onImportFullBackup: (json: string) => void;
}

const APP_CHANNELS: ChannelId[] = ["game", "chat", "media", "aux"];

function buildAdminBootTaskCmd(exePath: string | null): string {
  const safePath = (
    exePath ?? "$env:USERPROFILE\\OneDrive\\Desktop\\AudioMix\\target\\release\\audiomix.exe"
  ).replace(/"/g, '`"');
  return (
    `$exe = "${safePath}"; ` +
    '$act = New-ScheduledTaskAction -Execute $exe -Argument "--minimized"; ' +
    '$trg = New-ScheduledTaskTrigger -AtLogOn -User $env:USERNAME; ' +
    '$set = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero); ' +
    'Register-ScheduledTask -TaskName "AudioMixAutostart" -Action $act -Trigger $trg -Settings $set -RunLevel Highest -Force'
  );
}

export const AppRouterModal: React.FC<AppRouterModalProps> = ({
  preset,
  devices,
  sessions,
  onClose,
  onRefresh,
  onAssignApp,
  onSetOutputDevice,
  onSetChannelOutputDevice,
  onToggleLinkOutputs,
  onSetChannelInputDevice,
  onSetAppHidden,
  onToggleShowTestGen,
  onSetDucking,
  onToggleVirtualDspMode,
  onToggleNativeVirtualSpeakers,
  onSetOverlayHotkey,
  onOpenUsbipDownload,
  onLaunchUsbipInstaller,
  onExportFullBackup,
  onImportFullBackup,
}) => {
  const hiddenSet = new Set(preset.hidden_apps.map((h) => h.toLowerCase()));
  const backupInputRef = useRef<HTMLInputElement | null>(null);
  const [copiedTask, setCopiedTask] = useState(false);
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
  const adminBootTaskCmd = buildAdminBootTaskCmd(native.audiomix_exe_path);

  const handleCopyBootTask = () => {
    void navigator.clipboard?.writeText(adminBootTaskCmd);
    setCopiedTask(true);
    window.setTimeout(() => setCopiedTask(false), 2400);
  };
  const duck = preset.ducking ?? {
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
  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal-panel" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <Cable size={16} color="#38bdf8" />
            <span style={{ fontWeight: 700, fontSize: 14 }}>
              WASAPI Device Routing &amp; App Session Mixer
            </span>
          </div>
          <div style={{ display: "flex", gap: 8 }}>
            <button
              className={`btn small ${preset.show_test_gen ? "active" : ""}`}
              onClick={onToggleShowTestGen}
              title="Show or hide the built-in DSP test signal generator dropdown on mixer channel headers"
            >
              <Waves size={12} /> Test Gen: {preset.show_test_gen ? "ON" : "OFF"}
            </button>
            <button className="btn small" onClick={onRefresh}>
              <RefreshCw size={12} /> Refresh
            </button>
            <button className="btn small" onClick={onClose}>
              <X size={13} /> Close
            </button>
          </div>
        </div>

        <div className="modal-body">
          {/* Built-In AudioMix Native Virtual Speakers (Zero 3rd-Party Virtual Cable Apps) */}
          <div
            className="dsp-module-card"
            style={{
              gap: 8,
              borderColor: preset.native_virtual_speakers
                ? "rgba(52, 211, 153, 0.65)"
                : "var(--border-subtle)",
            }}
          >
            <div className="dsp-module-header" style={{ flexWrap: "wrap", gap: 6 }}>
              <span style={{ display: "flex", alignItems: "center", gap: 6, flexWrap: "wrap" }}>
                <Speaker
                  size={13}
                  color={preset.native_virtual_speakers ? "#34d399" : "var(--accent-personal)"}
                />
                AudioMix Native Virtual Speakers (Built-In 4-Channel Live DSP)
                <span
                  style={{
                    fontSize: 9.5,
                    padding: "1px 6px",
                    borderRadius: 4,
                    fontWeight: 700,
                    background: native.usbip_installed
                      ? "rgba(52, 211, 153, 0.16)"
                      : "rgba(251, 191, 36, 0.16)",
                    color: native.usbip_installed ? "#34d399" : "#fbbf24",
                  }}
                >
                  {native.usbip_installed
                    ? `usbip-win2 Ready (${attachedCount}/4 attached)`
                    : "1-Time Driver Setup Required"}
                </span>
                {native.usbip_installed && !preset.native_virtual_speakers && attachedCount < 4 && (
                  <span
                    style={{
                      fontSize: 9.5,
                      padding: "1px 6px",
                      borderRadius: 4,
                      fontWeight: 700,
                      display: "inline-flex",
                      alignItems: "center",
                      gap: 3,
                      background: native.is_elevated
                        ? "rgba(52, 211, 153, 0.14)"
                        : "rgba(251, 191, 36, 0.14)",
                      color: native.is_elevated ? "#34d399" : "#fbbf24",
                    }}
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
              </span>
              <button
                className={`btn small ${preset.native_virtual_speakers ? "active" : ""}`}
                onClick={onToggleNativeVirtualSpeakers}
                disabled={!preset.native_virtual_speakers && !native.usbip_installed}
                title={
                  !native.usbip_installed && !preset.native_virtual_speakers
                    ? "Complete Step 1 below to install usbip-win2 first, then click Refresh"
                    : preset.native_virtual_speakers
                      ? "Detach AudioMix native speakers and restore direct physical output"
                      : "Spawn 4 playback-only AudioMix speakers (Game, Chat, Media, Aux) directly into our RT DSP engine"
                }
              >
                <Power size={10} />{" "}
                {preset.native_virtual_speakers
                  ? "Native Speakers: ON"
                  : "Enable Native Speakers (4-Ch)"}
              </button>
            </div>

            <div style={{ fontSize: 11, color: "var(--text-secondary)", lineHeight: 1.45 }}>
              Spawns <b>4 playback-only virtual USB speakers</b> directly inside AudioMix (zero fake microphones,
              zero 3rd-party cable apps, ~10 ms direct-to-DSP latency). Each channel runs its own live{" "}
              <b>10-band EQ, Bass Boost, Stereo Width, Compressor &amp; Limiter</b>.
            </div>

            <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
              {APP_CHANNELS.map((chId, i) => {
                const isAttached = Boolean(native.attached_mask[i]);
                const sink = preset.channel_virtual_sinks?.[i];
                const chColor = CHANNEL_META[chId].color;
                return (
                  <span
                    key={chId}
                    className={`dsp-chip ${isAttached ? "on" : ""}`}
                    style={{
                      fontSize: 10,
                      padding: "2px 7px",
                      color: isAttached ? chColor : "var(--text-muted)",
                      borderColor: isAttached ? chColor : "var(--border-subtle)",
                    }}
                  >
                    {isAttached ? "● " : "○ "}
                    AudioMix - {CHANNEL_META[chId].label}
                    {sink ? " (Live)" : ""}
                  </span>
                );
              })}
            </div>

            {native.last_error && (
              <div
                style={{
                  fontSize: 10.5,
                  color: "#fda4af",
                  background: "rgba(244, 63, 94, 0.1)",
                  border: "1px solid rgba(244, 63, 94, 0.3)",
                  borderRadius: 6,
                  padding: "6px 8px",
                  lineHeight: 1.45,
                }}
              >
                {native.last_error}
              </div>
            )}

            {!native.usbip_installed ? (
              <div
                style={{
                  display: "flex",
                  flexDirection: "column",
                  gap: 8,
                  padding: "8px 10px",
                  borderRadius: 6,
                  background: "var(--bg-well)",
                  border: "1px solid rgba(251, 191, 36, 0.32)",
                  fontSize: 11,
                  color: "var(--text-secondary)",
                  lineHeight: 1.5,
                }}
              >
                <div style={{ fontWeight: 700, color: "var(--text-primary)", fontSize: 11.5 }}>
                  How to Set Up Native Virtual Speakers (1-Time Free Setup)
                </div>
                <div>
                  <b>1. Install the official signed <code>usbip-win2</code> USB bus driver:</b>{" "}
                  Windows requires a signed kernel driver to expose virtual USB audio devices. AudioMix uses
                  the free open-source <b>usbip-win2</b> driver together with Windows' built-in{" "}
                  <code>usbaudio.sys</code> — no 3rd-party mixer app needed.
                </div>
                <div style={{ display: "flex", flexWrap: "wrap", gap: 6, alignItems: "center" }}>
                  {installerFileName && (
                    <button
                      className="btn small active"
                      onClick={onLaunchUsbipInstaller}
                      title={`Run ${native.downloaded_installer_path}`}
                    >
                      <Download size={11} /> Run Downloaded {installerFileName}
                    </button>
                  )}
                  <button
                    className={`btn small ${installerFileName ? "" : "active"}`}
                    onClick={onOpenUsbipDownload}
                    title={`Open ${native.releases_url}`}
                  >
                    <ExternalLink size={11} /> Download usbip-win2 (GitHub Releases)
                  </button>
                  <span style={{ fontSize: 10, color: "var(--text-muted)" }}>
                    Download <code>USBip-*-x64.exe</code> from Releases and run it.
                  </span>
                </div>
                <div>
                  <b>2. Finish the installer &amp; click Refresh:</b> Accept the Windows security prompt
                  (reboot if Windows asks), then click <b>Refresh</b> at the top-right of this window.
                </div>
                <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                  <span>
                    <b>3. Activate &amp; Auto-Start (Zero UAC):</b> Mounting virtual USB speakers requires
                    Administrator rights. Run AudioMix as Administrator once, or register our elevated boot
                    task in Admin PowerShell so all 4 speakers attach silently on every login.
                  </span>
                  <button
                    className="btn small"
                    onClick={handleCopyBootTask}
                    title="Copy PowerShell command to register an elevated AudioMix boot task"
                    style={{ flexShrink: 0 }}
                  >
                    {copiedTask ? <Check size={11} color="#34d399" /> : <Copy size={11} />}
                    {copiedTask ? "Copied!" : "Copy Boot Task"}
                  </button>
                </div>
              </div>
            ) : !preset.native_virtual_speakers && !native.is_elevated ? (
              <div
                style={{
                  display: "flex",
                  flexDirection: "column",
                  gap: 6,
                  padding: "8px 10px",
                  borderRadius: 6,
                  background: "var(--bg-well)",
                  border: "1px solid rgba(251, 191, 36, 0.32)",
                  fontSize: 10.5,
                  color: "var(--text-secondary)",
                  lineHeight: 1.5,
                }}
              >
                <div style={{ color: "#fbbf24", fontWeight: 700, display: "flex", alignItems: "center", gap: 5 }}>
                  <ShieldAlert size={12} /> usbip-win2 is installed, but AudioMix isn&apos;t running as Administrator yet
                </div>
                <div>
                  Windows requires Administrator privileges to call <code>usbip.exe attach</code> and mount
                  your 4 virtual speakers. Choose either option:
                </div>
                <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
                  <span>
                    • <b>Recommended (Zero UAC Prompts on Boot):</b> Click <b>Copy Boot Task</b>, paste once
                    in <b>PowerShell (Administrator)</b>, then run{" "}
                    <code>Start-ScheduledTask -TaskName &quot;AudioMixAutostart&quot;</code>.<br />
                    • <b>Quick 1-Time Test:</b> Quit AudioMix from the system tray, right-click{" "}
                    <code>audiomix.exe</code> → <b>Run as administrator</b>, then click{" "}
                    <b>Enable Native Speakers (4-Ch)</b>.
                  </span>
                  <button
                    className="btn small active"
                    onClick={handleCopyBootTask}
                    title="Copy PowerShell command to register an elevated AudioMix boot task (zero UAC prompts)"
                    style={{ flexShrink: 0 }}
                  >
                    {copiedTask ? <Check size={11} color="#34d399" /> : <Copy size={11} />}
                    {copiedTask ? "Copied!" : "Copy Boot Task"}
                  </button>
                </div>
              </div>
            ) : (
              <div
                style={{
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "space-between",
                  gap: 8,
                  padding: "6px 8px",
                  borderRadius: 6,
                  background: "var(--bg-well)",
                  border: "1px solid var(--border-subtle)",
                  fontSize: 10.5,
                  color: "var(--text-secondary)",
                }}
              >
                <span>
                  {preset.native_virtual_speakers ? (
                    <>
                      <b>Active:</b> Drag apps onto <b>GAME</b>, <b>CHAT</b>, <b>MEDIA</b>, or <b>AUX</b> to
                      route them into each speaker&apos;s live 10-band EQ &amp; DSP. Quitting AudioMix restores
                      your physical speakers automatically.
                    </>
                  ) : (
                    <>
                      <b>Admin Ready:</b> Click <b>Enable Native Speakers (4-Ch)</b> above to create all 4
                      speakers now. Want silent startup on boot? Register the elevated Boot Task once in Admin
                      PowerShell.
                    </>
                  )}
                </span>
                <button
                  className="btn small"
                  onClick={handleCopyBootTask}
                  title="Copy PowerShell command to register an elevated AudioMix boot task (zero UAC prompts on startup)"
                  style={{ flexShrink: 0 }}
                >
                  {copiedTask ? <Check size={11} color="#34d399" /> : <Copy size={11} />}
                  {copiedTask ? "Copied!" : "Copy Boot Task"}
                </button>
              </div>
            )}
          </div>

          {/* Global Quick-Mixer Overlay Hotkey (Win+G-style instant compact mixer) */}
          <div className="dsp-module-card" style={{ gap: 6 }}>
            <div className="dsp-module-header">
              <span style={{ display: "flex", alignItems: "center", gap: 6 }}>
                <Keyboard size={13} color="var(--accent-personal)" />
                Quick-Mixer Overlay Shortcut (Global Windows Hotkey)
              </span>
              <select
                value={preset.overlay_hotkey || "None"}
                onChange={(e) => onSetOverlayHotkey(e.target.value)}
                style={{ width: 170, fontSize: 11 }}
                title="Press this shortcut anywhere in Windows or games to pop open/hide the compact Mini Mixer Overlay"
              >
                <option value="Ctrl+Alt+M">Ctrl + Alt + M (Default)</option>
                <option value="Win+Alt+A">Win + Alt + A</option>
                <option value="Alt+Shift+M">Alt + Shift + M</option>
                <option value="Ctrl+Shift+A">Ctrl + Shift + A</option>
                <option value="Ctrl+Alt+A">Ctrl + Alt + A</option>
                <option value="F9">F9</option>
                <option value="None">Disabled</option>
              </select>
            </div>
            <div style={{ fontSize: 11, color: "var(--text-secondary)", lineHeight: 1.4 }}>
              Press <b>{preset.overlay_hotkey && preset.overlay_hotkey !== "None" ? preset.overlay_hotkey : "your chosen shortcut"}</b> from any app or borderless game — even while AudioMix is in the system tray — to toggle a floating Quick-Mixer with all 5 channels, active apps, volume sliders, live VU meters, and 1-click mute. Press again or hit <b>Esc</b> to hide.
            </div>
          </div>

          {/* Optional External Virtual Cable Fallback (only prominent if external cables are installed or active) */}
          {(devices.virtual_cables.length > 0 || (preset.virtual_dsp_mode && !preset.native_virtual_speakers)) && (
            <div
              className="dsp-module-card"
              style={{
                gap: 8,
                borderColor:
                  preset.virtual_dsp_mode && !preset.native_virtual_speakers
                    ? "rgba(52, 211, 153, 0.55)"
                    : "var(--border-subtle)",
              }}
            >
              <div className="dsp-module-header">
                <span style={{ display: "flex", alignItems: "center", gap: 6 }}>
                  <Waves
                    size={13}
                    color={
                      preset.virtual_dsp_mode && !preset.native_virtual_speakers
                        ? "#34d399"
                        : "var(--accent-personal)"
                    }
                  />
                  External Virtual Cable Mode ({devices.virtual_cables.length} detected)
                </span>
                <button
                  className={`btn small ${preset.virtual_dsp_mode && !preset.native_virtual_speakers ? "active" : ""}`}
                  onClick={onToggleVirtualDspMode}
                  disabled={!preset.virtual_dsp_mode && devices.virtual_cables.length === 0}
                >
                  <Power size={10} />{" "}
                  {preset.virtual_dsp_mode && !preset.native_virtual_speakers
                    ? "External Cables: ON"
                    : `Use External Cables (${devices.virtual_cables.length})`}
                </button>
              </div>
              <div style={{ fontSize: 11, color: "var(--text-secondary)" }}>
                Detected: {devices.virtual_cables.map((c) => c.label).join(", ")}
              </div>
            </div>
          )}

          {/* Output Buses */}
          <div>
            <div className="dsp-module-header" style={{ marginBottom: 8 }}>
              <span>Master Output Devices (WASAPI Shared Mode · {devices.engine_sample_rate} Hz)</span>
            </div>
            <div className="device-grid">
              <div className="dsp-module-card">
                <div style={{ display: "flex", alignItems: "center", gap: 6, color: "#38bdf8", fontWeight: 700, fontSize: 11 }}>
                  <Headphones size={13} /> PERSONAL MIX OUTPUT
                </div>
                <select
                  value={preset.personal_output_device ?? ""}
                  onChange={(e) =>
                    onSetOutputDevice("personal", e.target.value || null)
                  }
                >
                  <option value="">System Default Output</option>
                  {devices.outputs
                    .filter(
                      (d) =>
                        !(preset.native_virtual_speakers || preset.virtual_dsp_mode) ||
                        !d.is_virtual
                    )
                    .map((d) => (
                      <option key={d.name} value={d.name}>
                        {d.is_virtual ? "[Virtual] " : ""}
                        {d.name} ({d.sample_rate} Hz)
                      </option>
                    ))}
                </select>
              </div>

              <div className="dsp-module-card">
                <div style={{ display: "flex", alignItems: "center", gap: 6, color: "#c084fc", fontWeight: 700, fontSize: 11 }}>
                  <Radio size={13} /> STREAM MIX OUTPUT (OBS / Virtual Cable)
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
          </div>

          {/* Per-Channel Playback Output Devices + Link All */}
          <div>
            <div className="dsp-module-header" style={{ marginBottom: 8 }}>
              <span>Playback Channel Output Devices (Game / Chat / Media / Aux)</span>
              <button
                className={`btn small ${preset.link_output_devices ? "active" : ""}`}
                onClick={onToggleLinkOutputs}
              >
                {preset.link_output_devices ? <Link2 size={11} /> : <Unlink size={11} />}
                {preset.link_output_devices ? "Linked All: ON" : "Linked All: OFF"}
              </button>
            </div>
            <div style={{ display: "grid", gridTemplateColumns: "repeat(4, minmax(0, 1fr))", gap: 8 }}>
              {APP_CHANNELS.map((id, idx) => {
                const ch = preset.channels[idx];
                const meta = CHANNEL_META[id];
                return (
                  <div key={id} className="dsp-module-card" style={{ gap: 5 }}>
                    <span style={{ fontWeight: 700, fontSize: 11, color: meta.color }}>
                      {meta.label} OUT
                    </span>
                    <select
                      value={ch.output_device ?? preset.personal_output_device ?? ""}
                      onChange={(e) =>
                        onSetChannelOutputDevice(id, e.target.value || null)
                      }
                      style={{ fontSize: 11 }}
                    >
                      <option value="">System Default Output</option>
                      {devices.outputs
                        .filter(
                          (d) =>
                            !(preset.native_virtual_speakers || preset.virtual_dsp_mode) ||
                            !d.is_virtual
                        )
                        .map((d) => (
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
          </div>

          {/* Per-Channel Hardware / Virtual Audio Inputs */}
          <div>
            <div className="dsp-module-header" style={{ marginBottom: 8 }}>
              <span>Channel Input Endpoints (Mic &amp; Virtual Audio Cables with Adaptive ASRC)</span>
            </div>
            <div style={{ display: "grid", gridTemplateColumns: "repeat(5, minmax(0, 1fr))", gap: 8 }}>
              {CHANNEL_ORDER.map((id, idx) => {
                const ch = preset.channels[idx];
                const meta = CHANNEL_META[id];
                return (
                  <div key={id} className="dsp-module-card" style={{ gap: 5 }}>
                    <span style={{ fontWeight: 700, fontSize: 11, color: meta.color }}>
                      {meta.label}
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
          </div>

          {/* Windows Audio Session API (IAudioSessionManager2) App Assignment */}
          <div>
            <div className="dsp-module-header" style={{ marginBottom: 8 }}>
              <span>Running Windows Audio Apps (WASAPI IAudioSessionManager2)</span>
              <span style={{ fontSize: 10, color: "#64748b", textTransform: "none" }}>
                Assign apps to sync Personal Fader, Mute, Solo &amp; ChatMix directly
              </span>
            </div>

            {sessions.length === 0 ? (
              <div
                style={{
                  padding: 16,
                  textAlign: "center",
                  borderRadius: 8,
                  border: "1px dashed rgba(148,163,184,0.22)",
                  color: "#64748b",
                }}
              >
                No active external Windows audio sessions detected right now. Play audio in a
                game, Discord, Spotify, or browser and click Refresh.
              </div>
            ) : (
              <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                {sessions.map((s) => (
                  <div key={`${s.process_name.toLowerCase()}-${s.kind}`} className="session-row">
                    <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                      <span
                        className={`status-dot ${s.is_active ? "" : "warn"}`}
                        style={{
                          opacity: s.is_active ? 1 : 0.35,
                          flexShrink: 0,
                        }}
                      />
                      <div>
                        <div style={{ fontWeight: 600, fontSize: 12 }}>
                          {s.display_name}{" "}
                          <span style={{ color: "#64748b", fontWeight: 400, fontSize: 11 }}>
                            ({s.process_name})
                          </span>
                        </div>
                        <div style={{ fontSize: 10, color: "#64748b", fontFamily: "Consolas, monospace" }}>
                          Vol: {Math.round(s.volume * 100)}% {s.muted ? "· MUTED" : ""} · Peak:{" "}
                          {Math.round(s.peak * 100)}%
                        </div>
                      </div>
                    </div>

                      <div className="route-pills">
                        {s.kind === "capture" ? (
                          <span
                            className="btn small"
                            style={{
                              background: `${CHANNEL_META.mic.color}26`,
                              borderColor: CHANNEL_META.mic.color,
                              color: CHANNEL_META.mic.color,
                              cursor: "default",
                            }}
                          >
                            MIC (CAPTURE)
                          </span>
                        ) : (
                          <>
                            {APP_CHANNELS.map((chId) => {
                              const active = s.assigned_channel === chId;
                              const col = CHANNEL_META[chId].color;
                              return (
                                <button
                                  key={chId}
                                  className="btn small"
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
                                    onAssignApp(s.process_name, active ? null : chId)
                                  }
                                >
                                  {CHANNEL_META[chId].label}
                                </button>
                              );
                            })}
                            <button
                              className={`btn small ${
                                hiddenSet.has(s.process_name.toLowerCase()) ? "active" : ""
                              }`}
                              onClick={() =>
                                onSetAppHidden(
                                  s.process_name,
                                  !hiddenSet.has(s.process_name.toLowerCase())
                                )
                              }
                              title={
                                hiddenSet.has(s.process_name.toLowerCase())
                                  ? "Unhide app in Apps to be routed"
                                  : "Hide app from Apps to be routed"
                              }
                            >
                              {hiddenSet.has(s.process_name.toLowerCase()) ? (
                                <Eye size={11} />
                              ) : (
                                <EyeOff size={11} />
                              )}
                            </button>
                          </>
                        )}
                      </div>
                  </div>
                ))}
              </div>
            )}
          </div>

          {preset.hidden_apps.length > 0 && (
            <div>
              <div className="dsp-module-header" style={{ marginBottom: 8 }}>
                <span>Hidden Apps (Excluded from "Apps to be routed")</span>
                <span style={{ fontSize: 10, color: "#64748b", textTransform: "none" }}>
                  Click an app to restore it to the unassigned tray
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

          {/* Auto-Ducking (Voice Priority) Settings */}
          <div className="dsp-module-card" style={{ gap: 8 }}>
            <div className="dsp-module-header">
              <span style={{ display: "flex", alignItems: "center", gap: 6 }}>
                <AudioLines size={13} color="var(--accent-personal)" />
                Auto-Ducking (Voice Priority)
              </span>
              <button
                className={`btn small ${duck.enabled ? "active" : ""}`}
                onClick={() => onSetDucking({ ...duck, enabled: !duck.enabled })}
              >
                <Power size={10} /> {duck.enabled ? "ON" : "OFF"}
              </button>
            </div>

            <div
              style={{
                display: "grid",
                gridTemplateColumns: "1fr 1fr",
                gap: 10,
                fontSize: 11.5,
              }}
            >
              <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
                <span style={{ color: "var(--text-muted)", fontWeight: 600 }}>Triggers:</span>
                <label style={{ display: "flex", alignItems: "center", gap: 4, cursor: "pointer" }}>
                  <input
                    type="checkbox"
                    checked={duck.trigger_chat}
                    onChange={(e) =>
                      onSetDucking({ ...duck, trigger_chat: e.target.checked })
                    }
                  />
                  CHAT
                </label>
                <label style={{ display: "flex", alignItems: "center", gap: 4, cursor: "pointer" }}>
                  <input
                    type="checkbox"
                    checked={duck.trigger_mic}
                    onChange={(e) =>
                      onSetDucking({ ...duck, trigger_mic: e.target.checked })
                    }
                  />
                  MIC
                </label>
              </div>

              <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
                <span style={{ color: "var(--text-muted)", fontWeight: 600 }}>Duck Targets:</span>
                <label style={{ display: "flex", alignItems: "center", gap: 4, cursor: "pointer" }}>
                  <input
                    type="checkbox"
                    checked={duck.target_media}
                    onChange={(e) =>
                      onSetDucking({ ...duck, target_media: e.target.checked })
                    }
                  />
                  MEDIA
                </label>
                <label style={{ display: "flex", alignItems: "center", gap: 4, cursor: "pointer" }}>
                  <input
                    type="checkbox"
                    checked={duck.target_game}
                    onChange={(e) =>
                      onSetDucking({ ...duck, target_game: e.target.checked })
                    }
                  />
                  GAME
                </label>
              </div>
            </div>

            <div style={{ display: "grid", gridTemplateColumns: "repeat(4, 1fr)", gap: 10 }}>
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
                    onSetDucking({ ...duck, threshold_db: parseFloat(e.target.value) })
                  }
                />
              </div>
              <div className="param-row">
                <div className="param-label">
                  <span>Duck Amount</span>
                  <span>{duck.reduction_db.toFixed(0)} dB</span>
                </div>
                <input
                  type="range"
                  min={-24}
                  max={-3}
                  step={1}
                  value={duck.reduction_db}
                  onChange={(e) =>
                    onSetDucking({ ...duck, reduction_db: parseFloat(e.target.value) })
                  }
                />
              </div>
              <div className="param-row">
                <div className="param-label">
                  <span>Ping Filter</span>
                  <span>{(duck.min_trigger_ms ?? 150).toFixed(0)} ms</span>
                </div>
                <input
                  type="range"
                  min={0}
                  max={500}
                  step={25}
                  value={duck.min_trigger_ms ?? 150}
                  onChange={(e) =>
                    onSetDucking({ ...duck, min_trigger_ms: parseFloat(e.target.value) })
                  }
                  title="Minimum sustained voice duration before ducking engages (ignores brief notification pings)"
                />
              </div>
              <div className="param-row">
                <div className="param-label">
                  <span>Hold / Release</span>
                  <span>{duck.release_ms.toFixed(0)} ms</span>
                </div>
                <input
                  type="range"
                  min={150}
                  max={2000}
                  step={50}
                  value={duck.release_ms}
                  onChange={(e) =>
                    onSetDucking({ ...duck, release_ms: parseFloat(e.target.value) })
                  }
                />
              </div>
            </div>
          </div>

          {/* Full Settings Backup & Restore */}
          <div className="dsp-module-card" style={{ gap: 6 }}>
            <div className="dsp-module-header">
              <span>Full Settings Backup &amp; Restore</span>
              <div style={{ display: "flex", gap: 6 }}>
                <button className="btn small" onClick={onExportFullBackup}>
                  <Download size={11} /> Export Full Backup
                </button>
                <button
                  className="btn small active"
                  onClick={() => backupInputRef.current?.click()}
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
            <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
              Exports or restores your active mixer session, all saved user presets, app routes,
              hidden apps, auto-ducking rules, console theme, and custom colors in one portable file.
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};

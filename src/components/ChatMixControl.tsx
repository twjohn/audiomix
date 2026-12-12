import React from "react";
import { Gamepad2, MessageSquare, RotateCcw } from "lucide-react";
import { chatMixAttenuationDb, formatDb } from "../types/mixer";

interface ChatMixControlProps {
  value: number;
  onChange: (value: number) => void;
}

export const ChatMixControl: React.FC<ChatMixControlProps> = ({
  value,
  onChange,
}) => {
  const { gameDb, chatDb } = chatMixAttenuationDb(value);

  return (
    <div className="chatmix-card">
      <div className="chatmix-labels">
        <span style={{ display: "flex", alignItems: "center", gap: 4, color: "#22d3ee" }}>
          <Gamepad2 size={12} /> GAME {gameDb < -0.1 ? formatDb(gameDb) : "0 dB"}
        </span>
        <button
          className="btn small"
          style={{ padding: "2px 6px", fontSize: 9 }}
          onClick={() => onChange(0)}
          title="Center ChatMix (0 dB / 0 dB)"
        >
          <RotateCcw size={10} /> 50/50
        </button>
        <span style={{ display: "flex", alignItems: "center", gap: 4, color: "#a78bfa" }}>
          {chatDb < -0.1 ? formatDb(chatDb) : "0 dB"} CHAT <MessageSquare size={12} />
        </span>
      </div>

      <input
        type="range"
        min={-1}
        max={1}
        step={0.01}
        value={value}
        onChange={(e) => onChange(parseFloat(e.target.value))}
        onWheel={(e) => {
          e.preventDefault();
          const step = e.deltaY < 0 ? 0.05 : -0.05;
          const next = Math.max(-1, Math.min(1, Math.round((value + step) * 100) / 100));
          onChange(next);
        }}
        onDoubleClick={() => onChange(0)}
        className="chatmix-slider"
        aria-label="ChatMix Crossfader"
        title="Scroll wheel to nudge ChatMix · Double-click to center (50/50)"
      />

      <div
        className="chatmix-sublabels"
        style={{
          display: "flex",
          justifyContent: "space-between",
          fontSize: 9,
          color: "#64748b",
        }}
      >
        <span>Attenuates Chat</span>
        <span>ChatMix Crossfader</span>
        <span>Attenuates Game</span>
      </div>
    </div>
  );
};

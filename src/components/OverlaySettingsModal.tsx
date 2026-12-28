import { X } from 'lucide-react';
import {
  InputItem,
  OverlayChannel,
  OverlayEffect,
  OverlayMode,
} from '../contracts/schema';

interface OverlaySettingsModalProps {
  overlay: OverlayChannel;
  allInputs: InputItem[];
  onClose: () => void;
  onConfigure: (patch: Record<string, unknown>) => void;
  onToggle: () => void;
}

export function OverlaySettingsModal({
  overlay,
  allInputs,
  onClose,
  onConfigure,
  onToggle,
}: OverlaySettingsModalProps) {
  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4"
      role="dialog"
      aria-modal="true"
      aria-labelledby="ovl-modal-title"
    >
      <div className="w-full max-w-lg bg-[#111720] border border-[#263242] rounded-md overflow-hidden">
        <header className="flex items-center justify-between gap-4 px-5 py-3.5 border-b border-[#263242]">
          <div>
            <h2 id="ovl-modal-title" className="text-base font-semibold text-[#E8EEF5]">
              Overlay Channel {overlay.channel}
            </h2>
            <p className="text-xs text-[#94A3B8] mt-0.5">
              Slot independen {overlay.channel} dari 4 · tidak memengaruhi kanal overlay lainnya
            </p>
          </div>
          <button
            onClick={onClose}
            className="p-2 text-[#94A3B8] hover:text-[#E8EEF5] hover:bg-[#18212C] rounded"
            aria-label="Tutup Overlay Settings"
          >
            <X className="w-4 h-4" />
          </button>
        </header>

        <div className="p-5 space-y-4 text-xs">
          <div className="grid grid-cols-2 gap-3">
            <label className="space-y-1.5">
              <span className="text-[#94A3B8]">Input Sumber</span>
              <select
                value={overlay.inputId ?? ''}
                onChange={(e) =>
                  onConfigure({
                    channel: overlay.channel,
                    inputId: e.target.value || null,
                  })
                }
                className="w-full px-2.5 py-2 bg-[#0B0F14] border border-[#263242] rounded text-[#E8EEF5]"
              >
                <option value="">(Kosong)</option>
                {allInputs.map((i) => (
                  <option key={i.id} value={i.id}>
                    {i.index}. {i.name}
                  </option>
                ))}
              </select>
            </label>

            <label className="space-y-1.5">
              <span className="text-[#94A3B8]">Mode Tampilan</span>
              <select
                value={overlay.mode}
                onChange={(e) =>
                  onConfigure({
                    channel: overlay.channel,
                    mode: e.target.value as OverlayMode,
                  })
                }
                className="w-full px-2.5 py-2 bg-[#0B0F14] border border-[#263242] rounded text-[#E8EEF5]"
              >
                <option value="fullscreen">Fullscreen</option>
                <option value="pip">Picture-in-Picture (PIP)</option>
              </select>
            </label>
          </div>

          <div className="grid grid-cols-2 gap-3">
            <label className="space-y-1.5">
              <span className="text-[#94A3B8]">Efek Masuk / Keluar</span>
              <select
                value={overlay.effectInOut}
                onChange={(e) =>
                  onConfigure({
                    channel: overlay.channel,
                    effectInOut: e.target.value as OverlayEffect,
                  })
                }
                className="w-full px-2.5 py-2 bg-[#0B0F14] border border-[#263242] rounded text-[#E8EEF5]"
              >
                <option value="cut">Cut</option>
                <option value="fade">Fade</option>
                <option value="zoom">Zoom</option>
                <option value="slide">Slide</option>
              </select>
            </label>

            <label className="space-y-1.5">
              <span className="flex justify-between text-[#94A3B8]">
                <span>Durasi (ms)</span>
                <span className="font-mono tabular-nums text-[#E8EEF5]">
                  {overlay.durationMs}ms
                </span>
              </span>
              <input
                type="number"
                min={0}
                max={5000}
                step={50}
                value={overlay.durationMs}
                onChange={(e) =>
                  onConfigure({
                    channel: overlay.channel,
                    durationMs: Math.max(0, Math.min(5000, Number(e.target.value) || 0)),
                  })
                }
                className="w-full px-2.5 py-2 font-mono tabular-nums bg-[#0B0F14] border border-[#263242] rounded text-[#E8EEF5]"
              />
            </label>
          </div>

          <div>
            <div className="flex justify-between mb-1">
              <span className="text-[#94A3B8]">Alpha Opacity</span>
              <span className="font-mono tabular-nums text-[#E8EEF5]">
                {Math.round(overlay.alpha * 100)}%
              </span>
            </div>
            <input
              type="range"
              min={0}
              max={1}
              step={0.02}
              value={overlay.alpha}
              onChange={(e) =>
                onConfigure({
                  channel: overlay.channel,
                  alpha: Number(e.target.value),
                })
              }
              className="broadcast-slider w-full"
            />
          </div>

          {overlay.mode === 'pip' && (
            <div className="pt-3 border-t border-[#263242] space-y-3">
              <div className="text-xs font-medium text-[#E8EEF5]">
                Posisi &amp; Ukuran PIP (%)
              </div>
              <div className="grid grid-cols-2 gap-3 font-mono tabular-nums text-[#94A3B8]">
                {(['x', 'y', 'w', 'h'] as const).map((field) => (
                  <label key={field} className="space-y-1">
                    <span className="flex justify-between">
                      <span>{field.toUpperCase()}</span>
                      <span>{overlay.pipRect[field]}%</span>
                    </span>
                    <input
                      type="range"
                      min={field === 'w' || field === 'h' ? 10 : 0}
                      max={field === 'w' || field === 'h' ? 90 : 85}
                      value={overlay.pipRect[field]}
                      onChange={(e) =>
                        onConfigure({
                          channel: overlay.channel,
                          pipRect: {
                            ...overlay.pipRect,
                            [field]: Number(e.target.value),
                          },
                        })
                      }
                      className="broadcast-slider w-full"
                    />
                  </label>
                ))}
              </div>

              <div className="grid grid-cols-3 gap-3 items-end">
                <label className="space-y-1">
                  <span className="text-[#94A3B8]">Border ({overlay.border.width}px)</span>
                  <input
                    type="range"
                    min={0}
                    max={12}
                    value={overlay.border.width}
                    onChange={(e) =>
                      onConfigure({
                        channel: overlay.channel,
                        border: { ...overlay.border, width: Number(e.target.value) },
                      })
                    }
                    className="broadcast-slider w-full"
                  />
                </label>
                <label className="space-y-1">
                  <span className="text-[#94A3B8]">Radius ({overlay.border.radius}px)</span>
                  <input
                    type="range"
                    min={0}
                    max={28}
                    value={overlay.border.radius}
                    onChange={(e) =>
                      onConfigure({
                        channel: overlay.channel,
                        border: { ...overlay.border, radius: Number(e.target.value) },
                      })
                    }
                    className="broadcast-slider w-full"
                  />
                </label>
                <label className="space-y-1">
                  <span className="text-[#94A3B8]">Warna</span>
                  <input
                    type="color"
                    value={overlay.border.color}
                    onChange={(e) =>
                      onConfigure({
                        channel: overlay.channel,
                        border: { ...overlay.border, color: e.target.value },
                      })
                    }
                    className="w-full h-7 bg-transparent border border-[#263242] rounded cursor-pointer"
                  />
                </label>
              </div>
            </div>
          )}
        </div>

        <footer className="flex items-center justify-between gap-2 px-5 py-3 border-t border-[#263242] bg-[#0B0F14]/50">
          <button
            onClick={onToggle}
            className={`px-3.5 py-1.5 text-xs font-medium rounded border transition-colors ${
              overlay.active
                ? 'bg-[#2563EB] border-[#2563EB] text-white'
                : 'bg-[#18212C] border-[#334357] text-[#E8EEF5] hover:bg-[#1E2936]'
            }`}
          >
            {overlay.active ? `Matikan OVL ${overlay.channel}` : `Aktifkan OVL ${overlay.channel}`}
          </button>
          <button
            onClick={onClose}
            className="px-4 py-1.5 text-xs font-medium bg-[#18212C] hover:bg-[#1E2936] border border-[#334357] rounded text-[#E8EEF5]"
          >
            Selesai
          </button>
        </footer>
      </div>
    </div>
  );
}

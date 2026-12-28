import { useState } from 'react';
import { X, Trash2, Plus } from 'lucide-react';
import {
  InputItem,
  InputTrigger,
  MultiViewLayer,
  TriggerAction,
  TriggerEvent,
} from '../contracts/schema';
import { FeedCanvas } from './FeedCanvas';

interface InputSettingsModalProps {
  input: InputItem;
  allInputs: InputItem[];
  onClose: () => void;
  onUpdateSettings: (inputId: string, patch: Partial<InputItem>) => void;
  onUpdateLayers: (inputId: string, layers: MultiViewLayer[]) => void;
  onRemoveInput: (inputId: string) => void;
}

type TabId = 'general' | 'key_border' | 'multiview' | 'triggers';

export function InputSettingsModal({
  input,
  allInputs,
  onClose,
  onUpdateSettings,
  onUpdateLayers,
  onRemoveInput,
}: InputSettingsModalProps) {
  const [tab, setTab] = useState<TabId>(
    input.kind === 'multiview' ? 'multiview' : 'general'
  );
  const [name, setName] = useState(input.name);
  const [sourceRef, setSourceRef] = useState(input.sourceRef);
  const [titleText, setTitleText] = useState(input.titleText ?? '');
  const [subtitleText, setSubtitleText] = useState(input.subtitleText ?? '');

  const addLayer = () => {
    const candidate = allInputs.find((i) => i.id !== input.id) ?? allInputs[0];
    const nextLayer: MultiViewLayer = {
      id: `mv-${Date.now().toString(36)}`,
      inputId: candidate.id,
      x: 10 + input.layers.length * 6,
      y: 10 + input.layers.length * 6,
      scale: 40,
      crop: 0,
      zIndex: input.layers.length,
    };
    onUpdateLayers(input.id, [...input.layers, nextLayer]);
  };

  const updateLayer = (id: string, patch: Partial<MultiViewLayer>) => {
    onUpdateLayers(
      input.id,
      input.layers.map((l) => (l.id === id ? { ...l, ...patch } : l))
    );
  };

  const removeLayer = (id: string) => {
    onUpdateLayers(
      input.id,
      input.layers.filter((l) => l.id !== id)
    );
  };

  const addTrigger = () => {
    const nextTrg: InputTrigger = {
      id: `trg-${Date.now().toString(36)}`,
      event: 'OnTransitionIn',
      action: 'Overlay1Toggle',
      delayMs: 0,
      enabled: true,
    };
    onUpdateSettings(input.id, { triggers: [...input.triggers, nextTrg] });
  };

  const updateTrigger = (id: string, patch: Partial<InputTrigger>) => {
    onUpdateSettings(input.id, {
      triggers: input.triggers.map((t) => (t.id === id ? { ...t, ...patch } : t)),
    });
  };

  const removeTrigger = (id: string) => {
    onUpdateSettings(input.id, {
      triggers: input.triggers.filter((t) => t.id !== id),
    });
  };

  const tabs: { id: TabId; label: string }[] = [
    { id: 'general', label: 'General' },
    { id: 'key_border', label: 'Chroma Key & Border' },
    { id: 'multiview', label: `MultiView (${input.layers.length})` },
    { id: 'triggers', label: `Triggers (${input.triggers.length})` },
  ];

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4"
      role="dialog"
      aria-modal="true"
      aria-labelledby="input-settings-title"
    >
      <div className="w-full max-w-3xl bg-[#111720] border border-[#263242] rounded-md overflow-hidden flex flex-col max-h-[88vh]">
        <header className="flex items-center justify-between gap-4 px-5 py-3.5 border-b border-[#263242]">
          <div className="min-w-0">
            <h2
              id="input-settings-title"
              className="text-base font-semibold text-[#E8EEF5] truncate"
            >
              Input Settings — {input.index}. {input.name}
            </h2>
            <p className="text-xs text-[#94A3B8] mt-0.5">
              {input.kind.replace('_', '/')} · {input.resolution} · {input.fps} fps · Simulasi
            </p>
          </div>
          <button
            onClick={onClose}
            className="p-2 text-[#94A3B8] hover:text-[#E8EEF5] hover:bg-[#18212C] rounded transition-colors"
            aria-label="Tutup Input Settings"
          >
            <X className="w-4 h-4" />
          </button>
        </header>

        <div className="flex items-center gap-1 px-5 py-2 border-b border-[#263242] bg-[#0B0F14]/60 overflow-x-auto">
          {tabs.map((t) => (
            <button
              key={t.id}
              onClick={() => setTab(t.id)}
              className={`px-3 py-1.5 text-xs font-medium rounded whitespace-nowrap shrink-0 transition-colors ${
                tab === t.id
                  ? 'bg-[#18212C] text-[#E8EEF5] border border-[#334357]'
                  : 'text-[#94A3B8] hover:text-[#E8EEF5] border border-transparent'
              }`}
            >
              {t.label}
            </button>
          ))}
        </div>

        <div className="flex-1 overflow-y-auto p-5 grid grid-cols-1 md:grid-cols-12 gap-5">
          {/* Live Preview thumbnail column */}
          <div className="md:col-span-5 space-y-3">
            <div className="aspect-video w-full border border-[#263242] rounded overflow-hidden bg-[#080B0F]">
              <FeedCanvas input={input} allInputs={allInputs} animate />
            </div>
            <div className="text-xs text-[#94A3B8] space-y-1 font-mono tabular-nums">
              <div>ID: {input.id}</div>
              <div>
                Key: {input.colorKey.enabled ? `ON (H ${input.colorKey.hue}°)` : 'OFF'}
              </div>
              <div>
                Border: {input.border.width}px · Radius: {input.border.radius}px
              </div>
            </div>
            {allInputs.length > 2 && (
              <button
                onClick={() => {
                  onRemoveInput(input.id);
                  onClose();
                }}
                className="w-full px-3 py-2 text-xs font-medium rounded border border-[#DC2626]/50 text-[#FCA5A5] hover:bg-[#DC2626]/15 transition-colors flex items-center justify-center gap-1.5"
              >
                <Trash2 className="w-3.5 h-3.5" />
                Hapus Input
              </button>
            )}
          </div>

          {/* Form column */}
          <div className="md:col-span-7 space-y-4">
            {tab === 'general' && (
              <>
                <div>
                  <label className="block text-xs text-[#94A3B8] mb-1.5">
                    Nama Input
                  </label>
                  <input
                    value={name}
                    onChange={(e) => setName(e.target.value)}
                    onBlur={() => onUpdateSettings(input.id, { name: name.trim() || input.name })}
                    className="w-full px-3 py-2 text-sm bg-[#0B0F14] border border-[#263242] rounded text-[#E8EEF5] focus:outline-none focus:border-[#2563EB]"
                  />
                </div>
                <div>
                  <label className="block text-xs text-[#94A3B8] mb-1.5">
                    Source Reference (Simulasi)
                  </label>
                  <input
                    value={sourceRef}
                    onChange={(e) => setSourceRef(e.target.value)}
                    onBlur={() => onUpdateSettings(input.id, { sourceRef })}
                    className="w-full px-3 py-2 text-sm font-mono bg-[#0B0F14] border border-[#263242] rounded text-[#E8EEF5] focus:outline-none focus:border-[#2563EB]"
                  />
                </div>
                {input.kind === 'title' && (
                  <>
                    <div>
                      <label className="block text-xs text-[#94A3B8] mb-1.5">
                        Title Headline
                      </label>
                      <input
                        value={titleText}
                        onChange={(e) => {
                          setTitleText(e.target.value);
                          onUpdateSettings(input.id, { titleText: e.target.value });
                        }}
                        className="w-full px-3 py-2 text-sm bg-[#0B0F14] border border-[#263242] rounded text-[#E8EEF5] focus:outline-none focus:border-[#2563EB]"
                      />
                    </div>
                    <div>
                      <label className="block text-xs text-[#94A3B8] mb-1.5">
                        Subtitle
                      </label>
                      <input
                        value={subtitleText}
                        onChange={(e) => {
                          setSubtitleText(e.target.value);
                          onUpdateSettings(input.id, { subtitleText: e.target.value });
                        }}
                        className="w-full px-3 py-2 text-sm bg-[#0B0F14] border border-[#263242] rounded text-[#E8EEF5] focus:outline-none focus:border-[#2563EB]"
                      />
                    </div>
                  </>
                )}
              </>
            )}

            {tab === 'key_border' && (
              <div className="space-y-4">
                <div className="flex items-center justify-between py-2 border-b border-[#263242]">
                  <div>
                    <div className="text-sm font-medium text-[#E8EEF5]">
                      Colour / Chroma Key
                    </div>
                    <div className="text-xs text-[#94A3B8]">
                      Simulasi shader keying untuk green/blue screen
                    </div>
                  </div>
                  <button
                    onClick={() =>
                      onUpdateSettings(input.id, {
                        colorKey: {
                          ...input.colorKey,
                          enabled: !input.colorKey.enabled,
                        },
                      })
                    }
                    className={`px-3 py-1.5 text-xs font-medium rounded border transition-colors ${
                      input.colorKey.enabled
                        ? 'bg-[#16A34A] border-[#16A34A] text-white'
                        : 'bg-[#18212C] border-[#263242] text-[#94A3B8]'
                    }`}
                  >
                    {input.colorKey.enabled ? 'Enabled' : 'Disabled'}
                  </button>
                </div>

                <div className="space-y-3">
                  <div>
                    <div className="flex justify-between text-xs mb-1">
                      <span className="text-[#94A3B8]">Key Hue</span>
                      <span className="font-mono tabular-nums text-[#E8EEF5]">
                        {input.colorKey.hue}°
                      </span>
                    </div>
                    <input
                      type="range"
                      min={0}
                      max={360}
                      value={input.colorKey.hue}
                      onChange={(e) =>
                        onUpdateSettings(input.id, {
                          colorKey: { ...input.colorKey, hue: Number(e.target.value) },
                        })
                      }
                      className="broadcast-slider w-full"
                    />
                  </div>
                  <div>
                    <div className="flex justify-between text-xs mb-1">
                      <span className="text-[#94A3B8]">Tolerance</span>
                      <span className="font-mono tabular-nums text-[#E8EEF5]">
                        {input.colorKey.tolerance}%
                      </span>
                    </div>
                    <input
                      type="range"
                      min={0}
                      max={100}
                      value={input.colorKey.tolerance}
                      onChange={(e) =>
                        onUpdateSettings(input.id, {
                          colorKey: {
                            ...input.colorKey,
                            tolerance: Number(e.target.value),
                          },
                        })
                      }
                      className="broadcast-slider w-full"
                    />
                  </div>
                  <div>
                    <div className="flex justify-between text-xs mb-1">
                      <span className="text-[#94A3B8]">Spill Suppression</span>
                      <span className="font-mono tabular-nums text-[#E8EEF5]">
                        {input.colorKey.spill}%
                      </span>
                    </div>
                    <input
                      type="range"
                      min={0}
                      max={100}
                      value={input.colorKey.spill}
                      onChange={(e) =>
                        onUpdateSettings(input.id, {
                          colorKey: { ...input.colorKey, spill: Number(e.target.value) },
                        })
                      }
                      className="broadcast-slider w-full"
                    />
                  </div>
                </div>

                <div className="pt-3 border-t border-[#263242] space-y-3">
                  <div className="text-sm font-medium text-[#E8EEF5]">
                    Border &amp; Corner Radius
                  </div>
                  <div>
                    <div className="flex justify-between text-xs mb-1">
                      <span className="text-[#94A3B8]">Border Width</span>
                      <span className="font-mono tabular-nums text-[#E8EEF5]">
                        {input.border.width}px
                      </span>
                    </div>
                    <input
                      type="range"
                      min={0}
                      max={16}
                      value={input.border.width}
                      onChange={(e) =>
                        onUpdateSettings(input.id, {
                          border: { ...input.border, width: Number(e.target.value) },
                        })
                      }
                      className="broadcast-slider w-full"
                    />
                  </div>
                  <div>
                    <div className="flex justify-between text-xs mb-1">
                      <span className="text-[#94A3B8]">Radius</span>
                      <span className="font-mono tabular-nums text-[#E8EEF5]">
                        {input.border.radius}px
                      </span>
                    </div>
                    <input
                      type="range"
                      min={0}
                      max={32}
                      value={input.border.radius}
                      onChange={(e) =>
                        onUpdateSettings(input.id, {
                          border: { ...input.border, radius: Number(e.target.value) },
                        })
                      }
                      className="broadcast-slider w-full"
                    />
                  </div>
                  <div className="flex items-center justify-between">
                    <span className="text-xs text-[#94A3B8]">Border Color</span>
                    <input
                      type="color"
                      value={input.border.color}
                      onChange={(e) =>
                        onUpdateSettings(input.id, {
                          border: { ...input.border, color: e.target.value },
                        })
                      }
                      className="w-10 h-7 bg-transparent border border-[#263242] rounded cursor-pointer"
                    />
                  </div>
                </div>
              </div>
            )}

            {tab === 'multiview' && (
              <div className="space-y-3">
                <div className="flex items-center justify-between">
                  <p className="text-xs text-[#94A3B8]">
                    {input.kind === 'multiview'
                      ? 'Komposisi multi-layer background & foreground PIP.'
                      : 'Aktifkan layer di bawah untuk melihat komposisi multi-layer (berlaku pada tipe MultiView).'}
                  </p>
                  <button
                    onClick={addLayer}
                    className="px-2.5 py-1.5 text-xs font-medium bg-[#18212C] border border-[#263242] hover:border-[#334357] rounded text-[#E8EEF5] flex items-center gap-1 whitespace-nowrap"
                  >
                    <Plus className="w-3.5 h-3.5" /> Add Layer
                  </button>
                </div>

                {input.layers.length === 0 ? (
                  <div className="p-4 border border-dashed border-[#263242] rounded text-center text-xs text-[#64748B]">
                    Belum ada layer. Klik Add Layer untuk membuat komposisi split/PIP.
                  </div>
                ) : (
                  <div className="space-y-2">
                    {input.layers.map((layer) => (
                      <div
                        key={layer.id}
                        className="p-3 bg-[#18212C] border border-[#263242] rounded space-y-2"
                      >
                        <div className="flex items-center justify-between gap-2">
                          <select
                            value={layer.inputId}
                            onChange={(e) =>
                              updateLayer(layer.id, { inputId: e.target.value })
                            }
                            className="flex-1 px-2 py-1 text-xs bg-[#0B0F14] border border-[#263242] rounded text-[#E8EEF5]"
                          >
                            {allInputs.map((i) => (
                              <option key={i.id} value={i.id}>
                                {i.index}. {i.name}
                              </option>
                            ))}
                          </select>
                          <button
                            onClick={() => removeLayer(layer.id)}
                            className="p-1 text-[#94A3B8] hover:text-[#FCA5A5]"
                            aria-label="Hapus Layer"
                          >
                            <Trash2 className="w-3.5 h-3.5" />
                          </button>
                        </div>
                        <div className="grid grid-cols-2 gap-3 text-[11px] font-mono tabular-nums text-[#94A3B8]">
                          <label className="space-y-1">
                            <span className="flex justify-between">
                              <span>X</span>
                              <span>{layer.x}%</span>
                            </span>
                            <input
                              type="range"
                              min={0}
                              max={80}
                              value={layer.x}
                              onChange={(e) =>
                                updateLayer(layer.id, { x: Number(e.target.value) })
                              }
                              className="broadcast-slider w-full"
                            />
                          </label>
                          <label className="space-y-1">
                            <span className="flex justify-between">
                              <span>Y</span>
                              <span>{layer.y}%</span>
                            </span>
                            <input
                              type="range"
                              min={0}
                              max={80}
                              value={layer.y}
                              onChange={(e) =>
                                updateLayer(layer.id, { y: Number(e.target.value) })
                              }
                              className="broadcast-slider w-full"
                            />
                          </label>
                          <label className="space-y-1">
                            <span className="flex justify-between">
                              <span>Scale</span>
                              <span>{layer.scale}%</span>
                            </span>
                            <input
                              type="range"
                              min={15}
                              max={100}
                              value={layer.scale}
                              onChange={(e) =>
                                updateLayer(layer.id, { scale: Number(e.target.value) })
                              }
                              className="broadcast-slider w-full"
                            />
                          </label>
                          <label className="space-y-1">
                            <span className="flex justify-between">
                              <span>Z-Index</span>
                              <span>{layer.zIndex}</span>
                            </span>
                            <input
                              type="range"
                              min={0}
                              max={9}
                              value={layer.zIndex}
                              onChange={(e) =>
                                updateLayer(layer.id, { zIndex: Number(e.target.value) })
                              }
                              className="broadcast-slider w-full"
                            />
                          </label>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            )}

            {tab === 'triggers' && (
              <div className="space-y-3">
                <div className="flex items-center justify-between">
                  <p className="text-xs text-[#94A3B8]">
                    Otomasi event lifecycle vMix saat input masuk/keluar Program atau Overlay.
                  </p>
                  <button
                    onClick={addTrigger}
                    className="px-2.5 py-1.5 text-xs font-medium bg-[#18212C] border border-[#263242] hover:border-[#334357] rounded text-[#E8EEF5] flex items-center gap-1 whitespace-nowrap"
                  >
                    <Plus className="w-3.5 h-3.5" /> Add Trigger
                  </button>
                </div>
                {input.triggers.length === 0 ? (
                  <div className="p-4 border border-dashed border-[#263242] rounded text-center text-xs text-[#64748B]">
                    Belum ada trigger pada input ini.
                  </div>
                ) : (
                  <div className="space-y-2">
                    {input.triggers.map((trg) => (
                      <div
                        key={trg.id}
                        className="p-2.5 bg-[#18212C] border border-[#263242] rounded flex flex-wrap items-center gap-2"
                      >
                        <select
                          value={trg.event}
                          onChange={(e) =>
                            updateTrigger(trg.id, {
                              event: e.target.value as TriggerEvent,
                            })
                          }
                          className="px-2 py-1 text-xs bg-[#0B0F14] border border-[#263242] rounded text-[#E8EEF5]"
                        >
                          <option value="OnTransitionIn">OnTransitionIn</option>
                          <option value="OnTransitionOut">OnTransitionOut</option>
                          <option value="OnOverlayIn">OnOverlayIn</option>
                          <option value="OnOverlayOut">OnOverlayOut</option>
                          <option value="OnCompletion">OnCompletion</option>
                        </select>
                        <select
                          value={trg.action}
                          onChange={(e) =>
                            updateTrigger(trg.id, {
                              action: e.target.value as TriggerAction,
                            })
                          }
                          className="px-2 py-1 text-xs bg-[#0B0F14] border border-[#263242] rounded text-[#E8EEF5]"
                        >
                          <option value="Overlay1Toggle">Overlay1Toggle</option>
                          <option value="Overlay2Toggle">Overlay2Toggle</option>
                          <option value="Overlay3Toggle">Overlay3Toggle</option>
                          <option value="Overlay4Toggle">Overlay4Toggle</option>
                          <option value="AudioMuteToggle">AudioMuteToggle</option>
                        </select>
                        <button
                          onClick={() =>
                            updateTrigger(trg.id, { enabled: !trg.enabled })
                          }
                          className={`px-2 py-1 text-xs rounded border ${
                            trg.enabled
                              ? 'bg-[#16A34A]/20 border-[#16A34A] text-[#86EFAC]'
                              : 'bg-[#111720] border-[#263242] text-[#64748B]'
                          }`}
                        >
                          {trg.enabled ? 'On' : 'Off'}
                        </button>
                        <button
                          onClick={() => removeTrigger(trg.id)}
                          className="p-1 text-[#94A3B8] hover:text-[#FCA5A5] ml-auto"
                          aria-label="Hapus Trigger"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            )}
          </div>
        </div>

        <footer className="flex items-center justify-end gap-2 px-5 py-3 border-t border-[#263242] bg-[#0B0F14]/50">
          <button
            onClick={onClose}
            className="px-4 py-1.5 text-xs font-medium bg-[#18212C] hover:bg-[#1E2936] border border-[#334357] rounded text-[#E8EEF5] transition-colors"
          >
            Selesai
          </button>
        </footer>
      </div>
    </div>
  );
}

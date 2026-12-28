import { useRef, useState } from 'react';
import { Download, Upload, Save, Trash2 } from 'lucide-react';
import {
  ShortcutBinding,
  SwitcherState,
  validateSwitcherState,
} from '../contracts/schema';

export interface SavedPreset {
  id: string;
  name: string;
  savedAt: string;
  state: SwitcherState;
}

interface PresetsShortcutsViewProps {
  state: SwitcherState;
  presets: SavedPreset[];
  onSavePreset: (name: string) => void;
  onLoadPreset: (preset: SavedPreset) => void;
  onDeletePreset: (id: string) => void;
  onImportJsonState: (parsed: unknown, presetName: string) => { ok: boolean; errors: string[] };
  onUpdateShortcuts: (shortcuts: ShortcutBinding[]) => void;
}

export function PresetsShortcutsView({
  state,
  presets,
  onSavePreset,
  onLoadPreset,
  onDeletePreset,
  onImportJsonState,
  onUpdateShortcuts,
}: PresetsShortcutsViewProps) {
  const [presetName, setPresetName] = useState(state.activePresetName);
  const [importFeedback, setImportFeedback] = useState<{
    type: 'ok' | 'error';
    text: string;
    details?: string[];
  } | null>(null);
  const fileRef = useRef<HTMLInputElement | null>(null);

  const handleExport = () => {
    const blob = new Blob([JSON.stringify(state, null, 2)], {
      type: 'application/json',
    });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `oxidemix-${state.activePresetName.toLowerCase().replace(/[^a-z0-9]+/g, '-')}.json`;
    a.click();
    URL.revokeObjectURL(url);
  };

  const handleFileImport = (file: File) => {
    const reader = new FileReader();
    reader.onload = () => {
      try {
        const parsed = JSON.parse(String(reader.result));
        const preCheck = validateSwitcherState(parsed);
        if (!preCheck.valid) {
          setImportFeedback({
            type: 'error',
            text: `Impor ditolak oleh validator skema v1.0.0 (${preCheck.errors.length} pelanggaran). State aktif tidak berubah.`,
            details: preCheck.errors,
          });
          return;
        }
        const res = onImportJsonState(parsed, file.name.replace(/\.json$/i, ''));
        if (res.ok) {
          setImportFeedback({
            type: 'ok',
            text: `Preset "${file.name}" lolos validasi kontrak v1.0.0 dan berhasil dimuat.`,
          });
        } else {
          setImportFeedback({
            type: 'error',
            text: 'Impor ditolak oleh Contract Gate.',
            details: res.errors,
          });
        }
      } catch {
        setImportFeedback({
          type: 'error',
          text: 'File bukan JSON yang valid. State aktif tetap aman.',
        });
      }
    };
    reader.readAsText(file);
  };

  const handleShortcutKeyChange = (id: string, keyValue: string) => {
    const clean = keyValue.trim().slice(0, 12);
    if (!clean) return;
    onUpdateShortcuts(
      state.shortcuts.map((s) => (s.id === id ? { ...s, key: clean } : s))
    );
  };

  return (
    <div className="max-w-6xl mx-auto p-5 space-y-8">
      <section className="space-y-4">
        <div className="flex flex-wrap items-end justify-between gap-4">
          <div>
            <h1 className="text-lg font-semibold text-[#E8EEF5]">
              Presets &amp; Schema-Validated JSON I/O
            </h1>
            <p className="text-sm text-[#94A3B8] mt-1">
              Simpan konfigurasi lokal di browser (localStorage) atau ekspor/impor file preset JSON yang kompatibel dengan skema kontrak OxideMix v1.0.0.
            </p>
          </div>
          <div className="flex items-center gap-2">
            <button
              onClick={handleExport}
              className="px-3 py-1.5 text-xs font-medium bg-[#18212C] hover:bg-[#1E2936] border border-[#334357] rounded text-[#E8EEF5] flex items-center gap-1.5 whitespace-nowrap"
            >
              <Download className="w-3.5 h-3.5" /> Export JSON
            </button>
            <button
              onClick={() => fileRef.current?.click()}
              className="px-3 py-1.5 text-xs font-medium bg-[#2563EB] hover:bg-[#1D4ED8] border border-[#2563EB] rounded text-white flex items-center gap-1.5 whitespace-nowrap"
            >
              <Upload className="w-3.5 h-3.5" /> Import JSON
            </button>
            <input
              ref={fileRef}
              type="file"
              accept=".json,application/json"
              className="hidden"
              onChange={(e) => {
                const f = e.target.files?.[0];
                if (f) handleFileImport(f);
                e.target.value = '';
              }}
            />
          </div>
        </div>

        {importFeedback && (
          <div
            className={`p-3 rounded border text-xs ${
              importFeedback.type === 'ok'
                ? 'bg-[#16A34A]/10 border-[#16A34A]/60 text-[#86EFAC]'
                : 'bg-[#DC2626]/10 border-[#DC2626]/60 text-[#FCA5A5]'
            }`}
          >
            <div className="font-medium">{importFeedback.text}</div>
            {importFeedback.details && (
              <ul className="mt-1.5 list-disc list-inside space-y-0.5 font-mono text-[11px]">
                {importFeedback.details.map((d, idx) => (
                  <li key={idx}>{d}</li>
                ))}
              </ul>
            )}
          </div>
        )}

        <div className="flex flex-wrap items-center gap-2 p-3 bg-[#111720] border border-[#263242] rounded">
          <input
            value={presetName}
            onChange={(e) => setPresetName(e.target.value)}
            placeholder="Nama preset baru..."
            className="flex-1 min-w-[200px] px-3 py-1.5 text-sm bg-[#0B0F14] border border-[#263242] rounded text-[#E8EEF5] focus:outline-none focus:border-[#2563EB]"
          />
          <button
            onClick={() => {
              if (!presetName.trim()) return;
              onSavePreset(presetName.trim());
            }}
            className="px-3.5 py-1.5 text-xs font-medium bg-[#18212C] hover:bg-[#1E2936] border border-[#334357] rounded text-[#E8EEF5] flex items-center gap-1.5 whitespace-nowrap"
          >
            <Save className="w-3.5 h-3.5" /> Save Preset Snapshot
          </button>
        </div>

        <div className="overflow-x-auto border border-[#263242] rounded">
          <table className="w-full text-left text-xs">
            <thead className="bg-[#111720] text-[#94A3B8] border-b border-[#263242]">
              <tr>
                <th className="px-4 py-2.5 font-medium">Nama Preset</th>
                <th className="px-4 py-2.5 font-medium">Inputs / Overlays</th>
                <th className="px-4 py-2.5 font-medium">Versi Skema</th>
                <th className="px-4 py-2.5 font-medium">Disimpan</th>
                <th className="px-4 py-2.5 font-medium text-right">Aksi</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[#263242]">
              {presets.length === 0 ? (
                <tr>
                  <td colSpan={5} className="px-4 py-6 text-center text-[#64748B]">
                    Belum ada preset tersimpan. Klik Save Preset Snapshot di atas.
                  </td>
                </tr>
              ) : (
                presets.map((preset) => (
                  <tr key={preset.id} className="hover:bg-[#18212C]/50">
                    <td className="px-4 py-2.5 font-medium text-[#E8EEF5]">
                      {preset.name}
                    </td>
                    <td className="px-4 py-2.5 font-mono tabular-nums text-[#94A3B8]">
                      {preset.state.inputs.length} input · 4 ovl · 8 bus
                    </td>
                    <td className="px-4 py-2.5 font-mono text-[#94A3B8]">
                      v{preset.state.schemaVersion}
                    </td>
                    <td className="px-4 py-2.5 font-mono tabular-nums text-[#94A3B8]">
                      {new Date(preset.savedAt).toLocaleString()}
                    </td>
                    <td className="px-4 py-2.5 text-right whitespace-nowrap">
                      <button
                        onClick={() => onLoadPreset(preset)}
                        className="px-2.5 py-1 text-xs font-medium bg-[#18212C] hover:bg-[#1E2936] border border-[#334357] rounded text-[#E8EEF5] mr-1.5"
                      >
                        Load
                      </button>
                      <button
                        onClick={() => onDeletePreset(preset.id)}
                        className="p-1.5 text-[#94A3B8] hover:text-[#FCA5A5] align-middle"
                        aria-label={`Hapus preset ${preset.name}`}
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </section>

      <section className="pt-6 border-t border-[#263242] space-y-3">
        <div>
          <h2 className="text-lg font-semibold text-[#E8EEF5]">
            Keyboard Shortcuts
          </h2>
          <p className="text-sm text-[#94A3B8] mt-1">
            Shortcut aktif langsung saat berada di workspace Switcher (tidak terpanggil saat mengetik di kolom input teks).
          </p>
        </div>

        <div className="overflow-x-auto border border-[#263242] rounded">
          <table className="w-full text-left text-xs">
            <thead className="bg-[#111720] text-[#94A3B8] border-b border-[#263242]">
              <tr>
                <th className="px-4 py-2.5 font-medium">Aksi</th>
                <th className="px-4 py-2.5 font-medium">Command Kontrak</th>
                <th className="px-4 py-2.5 font-medium">Parameter</th>
                <th className="px-4 py-2.5 font-medium text-right">Tombol</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[#263242]">
              {state.shortcuts.map((sc) => (
                <tr key={sc.id} className="hover:bg-[#18212C]/50">
                  <td className="px-4 py-2.5 text-[#E8EEF5] font-medium">
                    {sc.label}
                  </td>
                  <td className="px-4 py-2.5 font-mono text-[#93C5FD]">
                    {sc.commandType}
                  </td>
                  <td className="px-4 py-2.5 font-mono text-[#94A3B8]">
                    {sc.payloadSummary}
                  </td>
                  <td className="px-4 py-2.5 text-right">
                    <input
                      value={sc.key}
                      onChange={(e) => handleShortcutKeyChange(sc.id, e.target.value)}
                      className="w-20 px-2 py-1 text-center font-mono text-xs bg-[#0B0F14] border border-[#334357] rounded text-[#E8EEF5] focus:outline-none focus:border-[#2563EB]"
                      aria-label={`Tombol shortcut untuk ${sc.label}`}
                    />
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>
    </div>
  );
}

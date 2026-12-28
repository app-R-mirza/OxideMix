import { useState } from 'react';
import { Check, Copy, ShieldAlert, ShieldCheck } from 'lucide-react';
import {
  CommandLogEntry,
  OXIDEMIX_JSON_SCHEMA_V1,
  SCHEMA_VERSION,
  SwitcherState,
} from '../contracts/schema';
import { evaluateInvariants } from '../engine/invariants';

interface ContractInspectorViewProps {
  state: SwitcherState;
  logs: CommandLogEntry[];
  onRunFaultTest: (kind: 'bad_overlay' | 'bad_version' | 'bad_gain') => void;
  onClearLogs: () => void;
}

export function ContractInspectorView({
  state,
  logs,
  onRunFaultTest,
  onClearLogs,
}: ContractInspectorViewProps) {
  const [copied, setCopied] = useState(false);
  const [filterStatus, setFilterStatus] = useState<'ALL' | 'VALID' | 'REJECTED'>('ALL');

  const invariants = evaluateInvariants(state);
  const schemaText = JSON.stringify(OXIDEMIX_JSON_SCHEMA_V1, null, 2);

  const visibleLogs = logs.filter((l) =>
    filterStatus === 'ALL' ? true : l.status === filterStatus
  );

  const copySchema = async () => {
    try {
      await navigator.clipboard.writeText(schemaText);
      setCopied(true);
      setTimeout(() => setCopied(false), 1600);
    } catch {
      setCopied(false);
    }
  };

  return (
    <div className="max-w-6xl mx-auto p-5 space-y-8">
      {/* Header */}
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <h1 className="text-lg font-semibold text-[#E8EEF5]">
            Contract Validator &amp; Freeze Gate
          </h1>
          <p className="text-sm text-[#94A3B8] mt-1">
            Setiap aksi switcher melewati validasi JSON Schema v{SCHEMA_VERSION} dan 4 invarian inti sebelum mutasi state diterapkan.
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <button
            onClick={() => onRunFaultTest('bad_overlay')}
            className="px-3 py-1.5 text-xs font-medium bg-[#18212C] hover:bg-[#1E2936] border border-[#DC2626]/50 text-[#FCA5A5] rounded whitespace-nowrap"
          >
            Test Overlay #5 (Invalid)
          </button>
          <button
            onClick={() => onRunFaultTest('bad_version')}
            className="px-3 py-1.5 text-xs font-medium bg-[#18212C] hover:bg-[#1E2936] border border-[#DC2626]/50 text-[#FCA5A5] rounded whitespace-nowrap"
          >
            Test Schema v2.0 (Invalid)
          </button>
          <button
            onClick={() => onRunFaultTest('bad_gain')}
            className="px-3 py-1.5 text-xs font-medium bg-[#18212C] hover:bg-[#1E2936] border border-[#DC2626]/50 text-[#FCA5A5] rounded whitespace-nowrap"
          >
            Test Gain +99dB (Invalid)
          </button>
        </div>
      </div>

      {/* Live Invariant Checks */}
      <section className="grid grid-cols-1 md:grid-cols-2 gap-3">
        {invariants.map((inv) => (
          <div
            key={inv.id}
            className="p-4 bg-[#111720] border border-[#263242] rounded flex items-start gap-3"
          >
            {inv.passed ? (
              <ShieldCheck className="w-4 h-4 text-[#16A34A] shrink-0 mt-0.5" />
            ) : (
              <ShieldAlert className="w-4 h-4 text-[#DC2626] shrink-0 mt-0.5" />
            )}
            <div className="min-w-0 space-y-1">
              <div className="flex items-center justify-between gap-2">
                <h2 className="text-sm font-semibold text-[#E8EEF5]">{inv.label}</h2>
                <span
                  className={`text-[11px] font-mono font-semibold shrink-0 ${
                    inv.passed ? 'text-[#86EFAC]' : 'text-[#FCA5A5]'
                  }`}
                >
                  {inv.passed ? 'PASS' : 'FAIL'}
                </span>
              </div>
              <p className="text-xs text-[#94A3B8]">{inv.description}</p>
              <p className="text-[11px] font-mono text-[#64748B] truncate">{inv.detail}</p>
            </div>
          </div>
        ))}
      </section>

      {/* Command & Validation Log */}
      <section className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h2 className="text-base font-semibold text-[#E8EEF5]">
            Command Dispatch Log ({visibleLogs.length})
          </h2>
          <div className="flex items-center gap-2">
            <div className="flex items-center gap-1 p-0.5 bg-[#111720] border border-[#263242] rounded">
              {(['ALL', 'VALID', 'REJECTED'] as const).map((status) => (
                <button
                  key={status}
                  onClick={() => setFilterStatus(status)}
                  className={`px-2.5 py-1 text-[11px] font-medium rounded transition-colors ${
                    filterStatus === status
                      ? 'bg-[#18212C] text-[#E8EEF5]'
                      : 'text-[#94A3B8] hover:text-[#E8EEF5]'
                  }`}
                >
                  {status}
                </button>
              ))}
            </div>
            <button
              onClick={onClearLogs}
              className="px-2.5 py-1 text-xs text-[#94A3B8] hover:text-[#E8EEF5] border border-[#263242] rounded"
            >
              Clear
            </button>
          </div>
        </div>

        <div className="overflow-x-auto border border-[#263242] rounded max-h-72 overflow-y-auto">
          <table className="w-full text-left text-xs">
            <thead className="bg-[#111720] text-[#94A3B8] border-b border-[#263242] sticky top-0">
              <tr>
                <th className="px-3 py-2 font-medium">Waktu</th>
                <th className="px-3 py-2 font-medium">Status</th>
                <th className="px-3 py-2 font-medium">Command</th>
                <th className="px-3 py-2 font-medium">Ringkasan / Error</th>
                <th className="px-3 py-2 font-medium text-right">Asal</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[#263242]">
              {visibleLogs.length === 0 ? (
                <tr>
                  <td colSpan={5} className="px-4 py-6 text-center text-[#64748B]">
                    Belum ada log command. Lakukan aksi di Switcher atau jalankan Fault Test di atas.
                  </td>
                </tr>
              ) : (
                visibleLogs.map((log) => (
                  <tr key={log.id} className="hover:bg-[#18212C]/40">
                    <td className="px-3 py-2 font-mono tabular-nums text-[#64748B] whitespace-nowrap">
                      {new Date(log.timestamp).toLocaleTimeString()}
                    </td>
                    <td
                      className={`px-3 py-2 font-mono font-semibold whitespace-nowrap ${
                        log.status === 'VALID' ? 'text-[#86EFAC]' : 'text-[#FCA5A5]'
                      }`}
                    >
                      {log.status}
                    </td>
                    <td className="px-3 py-2 font-mono text-[#93C5FD] whitespace-nowrap">
                      {log.commandType}
                    </td>
                    <td className="px-3 py-2 text-[#CBD5E1]">
                      <div>{log.summary}</div>
                      {log.errors.length > 0 && (
                        <div className="text-[11px] font-mono text-[#FCA5A5] mt-0.5">
                          {log.errors.join(' | ')}
                        </div>
                      )}
                    </td>
                    <td className="px-3 py-2 text-right font-mono text-[#64748B] whitespace-nowrap">
                      {log.origin}
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </section>

      {/* Schema + Lean Rust Reference */}
      <section className="grid grid-cols-1 lg:grid-cols-12 gap-5 pt-4 border-t border-[#263242]">
        <div className="lg:col-span-7 space-y-2">
          <div className="flex items-center justify-between">
            <h2 className="text-base font-semibold text-[#E8EEF5]">
              Locked Schema Snapshot (v{SCHEMA_VERSION})
            </h2>
            <button
              onClick={copySchema}
              className="px-2.5 py-1 text-xs font-medium bg-[#18212C] hover:bg-[#1E2936] border border-[#334357] rounded text-[#E8EEF5] flex items-center gap-1.5"
            >
              {copied ? <Check className="w-3.5 h-3.5 text-[#16A34A]" /> : <Copy className="w-3.5 h-3.5" />}
              {copied ? 'Copied' : 'Copy JSON'}
            </button>
          </div>
          <pre className="p-3 bg-[#0B0F14] border border-[#263242] rounded text-[11px] font-mono text-[#CBD5E1] overflow-auto max-h-80 leading-relaxed">
            {schemaText}
          </pre>
        </div>

        <div className="lg:col-span-5 space-y-3">
          <h2 className="text-base font-semibold text-[#E8EEF5]">
            Lean Rust Workspace Blueprint (Fase 2–4)
          </h2>
          <p className="text-xs text-[#94A3B8] leading-relaxed">
            Prioritas ukuran binary kecil &amp; runtime ringan untuk build native Rust yang dijalankan via GitHub Actions:
          </p>
          <div className="divide-y divide-[#263242] border border-[#263242] rounded bg-[#111720] text-xs">
            <div className="p-3">
              <div className="font-mono font-semibold text-[#E8EEF5]">oxidemix-core</div>
              <div className="text-[#94A3B8] mt-0.5">
                State machine deterministik, serde strict, zero GPU/FFmpeg deps. schemars hanya aktif di tool/CI feature.
              </div>
            </div>
            <div className="p-3">
              <div className="font-mono font-semibold text-[#E8EEF5]">oxidemix-control</div>
              <div className="text-[#94A3B8] mt-0.5">
                REST + WebSocket + Tally menggunakan tokio fitur selektif (tanpa fitur full) dan adapter vMix XML opsional.
              </div>
            </div>
            <div className="p-3">
              <div className="font-mono font-semibold text-[#E8EEF5]">oxidemix-media</div>
              <div className="text-[#94A3B8] mt-0.5">
                Dynamic/minimal FFmpeg build + compositor wgpu dengan bounded frame pool &amp; lazy decoder.
              </div>
            </div>
            <div className="p-3">
              <div className="font-mono font-semibold text-[#E8EEF5]">oxidemix-audio</div>
              <div className="text-[#94A3B8] mt-0.5">
                8 bus matrix (M, A–G), lock-free ring buffer tanpa alokasi heap di audio callback.
              </div>
            </div>
            <div className="p-3">
              <div className="font-mono font-semibold text-[#E8EEF5]">oxidemix-ui (egui + wgpu)</div>
              <div className="text-[#94A3B8] mt-0.5">
                Reactive redraw saat idle, backend GPU per OS saja, release profile: opt-level=&quot;s&quot;, lto=&quot;fat&quot;, panic=&quot;abort&quot;, strip=&quot;symbols&quot;.
              </div>
            </div>
          </div>
        </div>
      </section>
    </div>
  );
}

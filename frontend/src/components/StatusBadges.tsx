import React from 'react'
import type { PoolDiagnosis, ProbeVerdict } from '../api/types'

export const VerdictBadge: React.FC<{ verdict: ProbeVerdict }> = ({ verdict }) => {
  switch (verdict) {
    case 'OK':
      return (
        <span className="status-pill">
          <span className="status-dot bg-ok" />
          <span className="text-ok">OK</span>
        </span>
      )
    case 'TSPU_16KB_FREEZE':
      return (
        <span className="status-pill">
          <span className="status-dot bg-warn" />
          <span className="text-warn">ТСПУ 16–20 КБ</span>
        </span>
      )
    case 'DPI_SNI_RST':
      return (
        <span className="status-pill">
          <span className="status-dot bg-warn" />
          <span className="text-warn">DPI SNI RST</span>
        </span>
      )
    case 'DPI_SNI_DROP':
      return (
        <span className="status-pill">
          <span className="status-dot bg-warn" />
          <span className="text-warn">DPI SNI Drop</span>
        </span>
      )
    case 'IP_BLACKHOLE':
    case 'IP_RST':
      return (
        <span className="status-pill">
          <span className="status-dot bg-err" />
          <span className="text-err">
            {verdict === 'IP_BLACKHOLE' ? 'IP Blackhole' : 'IP RST'}
          </span>
        </span>
      )
    case 'DNS_HIJACK_OR_MITM':
      return (
        <span className="status-pill">
          <span className="status-dot bg-err" />
          <span className="text-err">DNS/SSL подмена</span>
        </span>
      )
    case 'GEO_BLOCK':
      return (
        <span className="status-pill">
          <span className="status-dot bg-geo" />
          <span className="text-geo">Геоблок</span>
        </span>
      )
    default:
      return (
        <span className="status-pill">
          <span className="status-dot bg-err" />
          <span className="text-err">{verdict}</span>
        </span>
      )
  }
}

export const PoolDiagnosisBadge: React.FC<{ diagnosis: PoolDiagnosis }> = ({ diagnosis }) => {
  switch (diagnosis) {
    case 'OK':
      return (
        <span className="status-pill">
          <span className="status-dot bg-ok" />
          <span className="text-ok">Доступен</span>
        </span>
      )
    case 'TSPU_DPI':
      return (
        <span className="status-pill">
          <span className="status-dot bg-warn" />
          <span className="text-warn">ТСПУ (устраняется Zapret)</span>
        </span>
      )
    case 'IP_BANNED':
      return (
        <span className="status-pill">
          <span className="status-dot bg-err" />
          <span className="text-err">Бан IP-пула (нужен VPN)</span>
        </span>
      )
    case 'GEO_BLOCKED':
      return (
        <span className="status-pill">
          <span className="status-dot bg-geo" />
          <span className="text-geo">Геоблок сервиса</span>
        </span>
      )
    default:
      return (
        <span className="status-pill">
          <span className="status-dot bg-muted" />
          <span>Ошибка</span>
        </span>
      )
  }
}

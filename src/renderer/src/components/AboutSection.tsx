/**
 * "About" panel content (Settings > App tab): shows the app name/version and
 * a "What's new" changelog parsed from docs/CHANGELOG.md, with the newest
 * entry expanded and older entries revealed on demand.
 */

import { useState } from 'react'
import changelogMd from '../../../../docs/CHANGELOG.md?raw'
import { parseChangelog } from '../../../shared/changelog'
import { APP_VERSION } from '../../../shared/version'
import { useT } from '../i18n'

const entries = parseChangelog(changelogMd)

function EntryBlock({ entry }: { entry: ReturnType<typeof parseChangelog>[number] }) {
  return (
    <div style={{ marginBottom: 20 }}>
      <div style={{ fontSize: 13, fontWeight: 500, color: 'var(--text-1)', marginBottom: 8 }}>
        {entry.version}
        {entry.date ? ` — ${entry.date}` : ''}
      </div>
      {entry.groups.map((group, i) => (
        <div key={`${group.title}-${i}`} style={{ marginBottom: 10 }}>
          {group.title ? (
            <div
              style={{
                fontSize: 12,
                fontWeight: 600,
                color: 'var(--text-2)',
                marginBottom: 4,
              }}
            >
              {group.title}
            </div>
          ) : null}
          <ul style={{ margin: 0, paddingLeft: 18 }}>
            {group.items.map((item, j) => (
              <li key={j} style={{ fontSize: 13, color: 'var(--text-1)', lineHeight: 1.6 }}>
                {item}
              </li>
            ))}
          </ul>
        </div>
      ))}
    </div>
  )
}

export function AboutSection() {
  const t = useT()
  const [showOlder, setShowOlder] = useState(false)
  const [newest, ...older] = entries

  return (
    <div style={{ paddingTop: 18, borderTop: '1px solid var(--hairline-strong)' }}>
      <div style={{ fontSize: 16, color: 'var(--text-1)', marginBottom: 16 }}>{t('about.heading')}</div>
      <div style={{ marginBottom: 24 }}>
        <div style={{ fontSize: 14, color: 'var(--text-1)' }}>Gmail</div>
        <div style={{ fontSize: 13, color: 'var(--text-2)', marginTop: 2 }}>
          {t('about.version', { version: APP_VERSION })}
        </div>
        <div style={{ fontSize: 13, color: 'var(--text-2)', marginTop: 8 }}>{t('about.devBuild')}</div>
      </div>
      <div>
        <div style={{ fontSize: 14, color: 'var(--text-1)', marginBottom: 12 }}>{t('about.whatsNew')}</div>
        {newest ? <EntryBlock entry={newest} /> : null}
        {older.length > 0 && !showOlder ? (
          <button
            type="button"
            onClick={() => setShowOlder(true)}
            style={{
              fontSize: 13,
              color: 'var(--accent)',
              background: 'none',
              border: 'none',
              cursor: 'pointer',
              padding: 0,
            }}
          >
            {t('about.showOlder')}
          </button>
        ) : null}
        {showOlder ? older.map((entry) => <EntryBlock key={entry.version} entry={entry} />) : null}
      </div>
    </div>
  )
}

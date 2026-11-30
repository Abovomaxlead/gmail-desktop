// Empty-state shown by tabs whose content lands in a later settings-parity
// task. Neutral, tokenized — not an error.
export function TabPlaceholder({ children }: { children: string }) {
  return (
    <div style={{ fontSize: 13, color: 'var(--text-2)', padding: '18px 0' }}>{children}</div>
  )
}

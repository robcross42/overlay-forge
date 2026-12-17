export function OwnerViewToggle({ userView, onToggle, compact = false }: {
  userView: boolean;
  onToggle: () => void;
  compact?: boolean;
}) {
  const label = userView ? "Switch to Admin view" : "Switch to User view";
  return <button type="button" onClick={onToggle} aria-label={compact ? label : undefined} title={compact ? label : undefined}>
    {compact ? (userView ? "ADM" : "USR") : label}
  </button>;
}

export function OwnerViewToggle({ userView, onToggle, compact = false, familyPreview = false, disabled = false }: {
  userView: boolean;
  onToggle: () => void;
  compact?: boolean;
  familyPreview?: boolean;
  disabled?: boolean;
}) {
  const label = familyPreview
    ? (userView ? "Return to Admin view" : "Preview family access")
    : (userView ? "Switch to Admin view" : "Switch to User view");
  const shortLabel = userView ? "ADM" : familyPreview ? "FAM" : "USR";
  return <button type="button" disabled={disabled} onClick={onToggle} aria-label={compact ? label : undefined} title={compact ? label : undefined}>
    {compact ? shortLabel : label}
  </button>;
}

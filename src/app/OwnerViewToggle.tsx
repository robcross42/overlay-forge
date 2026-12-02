export function OwnerViewToggle({ userView, onToggle }: { userView: boolean; onToggle: () => void }) {
  return <button type="button" onClick={onToggle}>
    {userView ? "Switch to Admin view" : "Switch to User view"}
  </button>;
}

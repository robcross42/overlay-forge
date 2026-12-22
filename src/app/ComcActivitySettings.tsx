export type ActivitySettings = {
  inactivityDays: number;
  inactivityCooldownDays: number;
  noSalesCooldownDays: number;
  minimumSales: number;
  minimumLookbackDays: number;
};

type ActivityField = keyof ActivitySettings;
export type ActivityDraft = Record<ActivityField, string>;

type FieldSpec = {
  label: string;
  min: number;
  max: number;
  hint: string;
};

const fields: Record<ActivityField, FieldSpec> = {
  inactivityDays: {
    label: "Inactivity threshold (days)", min: 0, max: 365,
    hint: "Latest sale must be within this window. 0 disables.",
  },
  inactivityCooldownDays: {
    label: "Activity cooldown (days)", min: 1, max: 365,
    hint: "Wait before rechecking inactive or low-volume cards.",
  },
  noSalesCooldownDays: {
    label: "No recorded sales cooldown (days)", min: 0, max: 365,
    hint: "Wait before rechecking cards with no recorded sales. 0 disables.",
  },
  minimumSales: {
    label: "Minimum recent sales", min: 0, max: 1000,
    hint: "For cards with recorded sales. 0 disables.",
  },
  minimumLookbackDays: {
    label: "Minimum sales lookback (days)", min: 1, max: 365,
    hint: "Window for the minimum sales count.",
  },
};

const keys = Object.keys(fields) as ActivityField[];
const defaults: ActivitySettings = {
  inactivityDays: 7,
  inactivityCooldownDays: 7,
  noSalesCooldownDays: 7,
  minimumSales: 0,
  minimumLookbackDays: 7,
};

export function activityDraft(settings: ActivitySettings = defaults): ActivityDraft {
  return Object.fromEntries(keys.map(key => [key, String(settings[key])])) as ActivityDraft;
}

function validField(key: ActivityField, value: string) {
  const number = Number(value);
  return value.trim() !== "" && Number.isInteger(number) &&
    number >= fields[key].min && number <= fields[key].max;
}

export function readActivitySettings(draft: ActivityDraft): ActivitySettings | null {
  if (!keys.every(key => validField(key, draft[key]))) return null;
  return Object.fromEntries(keys.map(key => [key, Number(draft[key])])) as ActivitySettings;
}

export function ComcActivitySettings({ draft, locked, activeRun, legacy, onChange }: {
  draft: ActivityDraft;
  locked: boolean;
  activeRun: boolean;
  legacy: boolean;
  onChange: (draft: ActivityDraft) => void;
}) {
  return <fieldset className="hockey-activity-settings" disabled={locked}>
    <legend>Market sales activity</legend>
    {legacy ? <small>This saved run uses the existing price rules. Activity settings will apply to new runs.</small> : <>
      <div className="comc-inventory-filters">
        {keys.map(key => {
          const { label, min, max, hint } = fields[key];
          return <label key={key}>{label}
            <input type="number" min={min} max={max} step={1} value={draft[key]}
              aria-invalid={!validField(key, draft[key])}
              onChange={event => onChange({ ...draft, [key]: event.target.value })} />
            <small>{hint}</small>
          </label>;
        })}
      </div>
      {activeRun && <small>The current run keeps its saved activity settings.</small>}
    </>}
  </fieldset>;
}

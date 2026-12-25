import type { BranchChoice } from '../types/ui';

const choices: { value: BranchChoice; label: string }[] = [
  { value: 'all', label: 'Both' },
  { value: 'terragar', label: 'Terragar' },
  { value: 'copenhagen', label: 'Copenhagen' },
];

interface Props {
  value: BranchChoice;
  onChange: (value: BranchChoice) => void;
}

/** Also serves as the map's legend, through the line in each button. */
export function BranchFilter({ value, onChange }: Props) {
  return (
    <div className="branch-filter" role="group" aria-label="Branch to show">
      {choices.map((choice) => (
        <button
          key={choice.value}
          type="button"
          data-branch={choice.value}
          aria-pressed={choice.value === value}
          onClick={() => {
            onChange(choice.value);
          }}
        >
          {choice.label}
        </button>
      ))}
    </div>
  );
}

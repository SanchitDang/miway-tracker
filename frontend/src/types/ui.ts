export type BranchChoice = 'all' | 'terragar' | 'copenhagen';

export interface Selection {
  kind: 'bus' | 'stop';
  id: string;
}

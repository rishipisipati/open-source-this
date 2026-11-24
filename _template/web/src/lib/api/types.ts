// Friendly aliases for generated schema types. Add one line per schema you use.
import type { components } from './schema';

type S = components['schemas'];
export type User = S['User'];
export type Problem = S['Problem'];

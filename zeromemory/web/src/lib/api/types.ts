// Friendly aliases for generated schema types. Add one line per schema you use.
import type { components } from './schema';

type S = components['schemas'];
export type User = S['User'];
export type Problem = S['Problem'];
export type EngineMode = S['EngineMode'];
export type Health = S['Health'];
// openapi-typescript drops `required` declared in an allOf branch without properties, so the
// persona fields are re-required here (the YAML lists them all as required on Persona).
export type PersonaFields = Required<S['PersonaFields']>;
export type Persona = PersonaFields & Omit<S['Persona'], keyof PersonaFields>;
export type PersonaCreate = Pick<PersonaFields, 'name' | 'system_prompt' | 'model' | 'voice_id'> & S['PersonaFields'];
export type Voice = S['Voice'];
export type EngineStatus = S['EngineStatus'];
export type LatencyProbe = S['LatencyProbe'];
export type CallTicket = S['CallTicket'];
export type VowStatus = S['VowStatus'];
export type ResidentCall = S['ResidentCall'];

/** The problem `type` slug (last path segment), e.g. "call-active". */
export function problemSlug(p: Problem | null | undefined): string {
  return p?.type?.split('/').pop() ?? '';
}

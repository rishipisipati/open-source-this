// Friendly aliases for generated schema types. Add one line per schema you use.
// openapi-typescript drops `required` from `allOf` parts that have no properties, so the composed
// Input/Place/Member/Trip types come out all-optional; the aliases below restore what the YAML requires.
import type { components } from './schema';

type S = components['schemas'];
export type User = S['User'];
export type Problem = S['Problem'];

export type Tag = S['Tag'];
export type PlaceKind = S['PlaceKind'];
export type Pace = S['Pace'];
export type Mode = S['Mode'];
export type Severity = S['Severity'];
export type MapData = S['MapData'];
export type XY = S['XY'];
export type TimeRange = S['TimeRange'];
export type WeeklyHours = S['WeeklyHours'];
export type PlaceFields = S['PlaceFields'];
export type PlaceInput = Required<S['PlaceFields']>;
export type Place = PlaceInput & { id: number; district_name: string; x_m: number; y_m: number; updated_at: string };
export type PlaceBrief = S['PlaceBrief'];
export type PlaceList = { items: Place[]; total: number };
export type MemberFields = S['MemberFields'];
export type Member = Required<Omit<S['MemberFields'], 'interests'>> & { id: number; interests: Partial<Record<Tag, number>> };
export type MemberBrief = S['MemberBrief'];
export type TripFields = S['TripFields'];
type TripCore = Required<Omit<S['TripFields'], 'stay_place_id'>> & { stay_place_id: number | null };
export type TripSummary = TripCore & S['TripCardFields'] & { members: MemberBrief[] };
export type Trip = TripCore &
  S['TripCardFields'] & { plan_version: number; intent: { tag: Tag; weight: number }[]; members: Member[]; created_at: string };
export type StopInput = S['StopInput'];
export type Layout = S['Layout'];
export type Plan = Omit<S['Plan'], 'layout'> & { layout: Layout };
export type Leg = S['Leg'];
export type StopEval = S['StopEval'];
export type DayEval = S['DayEval'];
export type Conflict = S['Conflict'];
export type Evaluation = S['Evaluation'];
export type SolveResult = S['SolveResult'];
export type ScoreTerm = S['ScoreTerm'];
export type RankedPlace = Omit<S['RankedPlace'], 'place'> & { place: Place };
export type RankResult = { items: RankedPlace[]; total: number; party_has_interests: boolean };

export const TAGS: Tag[] = [
  'art', 'history', 'food', 'coffee', 'nature', 'beach', 'nightlife', 'music',
  'family', 'shopping', 'design', 'views', 'wellness', 'markets', 'architecture', 'local',
];
export const KINDS: PlaceKind[] = ['stay', 'sight', 'food', 'activity', 'night'];
export const PACE_MAX: Record<Pace, number> = { relaxed: 3, balanced: 4, packed: 6 };

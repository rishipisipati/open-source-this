// Typed calls for every Wayfold operation. Casts restore the required fields that the generator drops
// (see types.ts); request bodies are checked against the generated schema by openapi-fetch.
import { api, unwrap } from './client';
import type {
  Evaluation, Layout, MapData, Member, MemberFields, Place, PlaceFields, PlaceInput, PlaceKind, PlaceList, Plan,
  RankResult, SolveResult, Tag, Trip, TripFields, TripSummary,
} from './types';

const path = (tripId: number) => ({ path: { tripId } });

export interface PlaceQuery {
  q?: string;
  kind?: PlaceKind[];
  district_id?: number;
  tag?: Tag[];
  max_price?: number;
  sort?: string;
  limit?: number;
}
export interface RankQuery extends Omit<PlaceQuery, 'sort'> {
  sort?: 'match' | 'distance' | 'rating';
}

export const wf = {
  map: async () => (await unwrap(api.GET('/api/map'))) as MapData,

  places: async (query: PlaceQuery = {}) =>
    (await unwrap(api.GET('/api/places', { params: { query: query as never } }))) as unknown as PlaceList,
  createPlace: async (body: PlaceInput) => (await unwrap(api.POST('/api/places', { body }))) as unknown as Place,
  updatePlace: async (placeId: number, body: PlaceFields) =>
    (await unwrap(api.PATCH('/api/places/{placeId}', { params: { path: { placeId } }, body }))) as unknown as Place,
  deletePlace: async (placeId: number) => {
    await unwrap(api.DELETE('/api/places/{placeId}', { params: { path: { placeId } } }));
  },

  trips: async () => ((await unwrap(api.GET('/api/trips'))) as unknown as { items: TripSummary[] }).items,
  createTrip: async (body: Required<Omit<TripFields, 'stay_place_id'>> & { stay_place_id?: number | null }) =>
    (await unwrap(api.POST('/api/trips', { body }))) as unknown as Trip,
  trip: async (tripId: number) => (await unwrap(api.GET('/api/trips/{tripId}', { params: path(tripId) }))) as unknown as Trip,
  updateTrip: async (tripId: number, body: TripFields) =>
    (await unwrap(api.PATCH('/api/trips/{tripId}', { params: path(tripId), body }))) as unknown as Trip,
  deleteTrip: async (tripId: number) => {
    await unwrap(api.DELETE('/api/trips/{tripId}', { params: path(tripId) }));
  },

  addMember: async (tripId: number, body: MemberFields & { name: string }) =>
    (await unwrap(api.POST('/api/trips/{tripId}/members', { params: path(tripId), body }))) as unknown as Member,
  updateMember: async (tripId: number, memberId: number, body: MemberFields) =>
    (await unwrap(
      api.PATCH('/api/trips/{tripId}/members/{memberId}', { params: { path: { tripId, memberId } }, body }),
    )) as unknown as Member,
  deleteMember: async (tripId: number, memberId: number) => {
    await unwrap(api.DELETE('/api/trips/{tripId}/members/{memberId}', { params: { path: { tripId, memberId } } }));
  },

  plan: async (tripId: number) => (await unwrap(api.GET('/api/trips/{tripId}/plan', { params: path(tripId) }))) as Plan,
  savePlan: async (tripId: number, version: number, layout: Layout) =>
    (await unwrap(api.PUT('/api/trips/{tripId}/plan', { params: path(tripId), body: { version, layout } }))) as Plan,
  evaluate: async (tripId: number, layout: Layout, signal?: AbortSignal) =>
    (await unwrap(api.POST('/api/trips/{tripId}/evaluate', { params: path(tripId), body: { layout }, signal }))) as Evaluation,
  solve: async (tripId: number, seed = 0) =>
    (await unwrap(api.POST('/api/trips/{tripId}/solve', { params: path(tripId), body: { seed } }))) as SolveResult,
  rank: async (tripId: number, query: RankQuery = {}) =>
    (await unwrap(
      api.GET('/api/trips/{tripId}/rank', { params: { path: { tripId }, query: query as never } }),
    )) as unknown as RankResult,
};

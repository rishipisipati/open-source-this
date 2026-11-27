import { reason, ApiError } from '../api/client';
import { wf } from '../api/wayfold';
import type { MapData, Place, Trip } from '../api/types';

/** The trip that is open (Planner/Discover/Party share it). Trip-scoped nav items appear once set. */
class TripContext {
  id = $state<number | null>(null);
  trip = $state<Trip | null>(null);
  error = $state<string | null>(null);
  notFound = $state(false);
  loading = $state(false);
  private seq = 0;

  open(id: number) {
    if (this.id === id) return;
    this.id = id;
    this.trip = null;
    void this.load();
  }
  async load() {
    const id = this.id;
    if (id == null) return;
    const my = ++this.seq;
    this.loading = true;
    this.error = null;
    this.notFound = false;
    try {
      const t = await wf.trip(id);
      if (my === this.seq) this.trip = t;
    } catch (e) {
      if (my !== this.seq) return;
      this.notFound = e instanceof ApiError && e.status === 404;
      this.error = reason(e);
    } finally {
      if (my === this.seq) this.loading = false;
    }
  }
  set(t: Trip) {
    if (t.id === this.id) this.trip = t;
  }
  forget(id: number) {
    if (this.id === id) {
      this.id = null;
      this.trip = null;
    }
  }
}
export const tripContext = new TripContext();

/** Shared, rarely-changing reads: map geometry and the place catalog (names, kinds, durations, x/y). */
class Catalog {
  map = $state<MapData | null>(null);
  mapError = $state<string | null>(null);
  places = $state<Place[]>([]);
  byId = $derived(new Map(this.places.map((p) => [p.id, p])));
  placesLoaded = $state(false);
  private mapReq: Promise<void> | null = null;
  private placesReq: Promise<void> | null = null;

  loadMap(force = false): Promise<void> {
    if (force) this.mapReq = null;
    this.mapReq ??= (async () => {
      this.mapError = null;
      try {
        this.map = await wf.map();
      } catch (e) {
        this.mapError = reason(e);
        this.mapReq = null;
      }
    })();
    return this.mapReq;
  }
  loadPlaces(force = false): Promise<void> {
    if (force) this.placesReq = null;
    this.placesReq ??= (async () => {
      try {
        const r = await wf.places({ limit: 500 });
        this.places = r.items;
        this.placesLoaded = true;
      } catch {
        this.placesReq = null;
      }
    })();
    return this.placesReq;
  }
  upsert(p: Place) {
    const i = this.places.findIndex((x) => x.id === p.id);
    this.places = i < 0 ? [...this.places, p] : this.places.map((x) => (x.id === p.id ? p : x));
  }
  remove(id: number) {
    this.places = this.places.filter((x) => x.id !== id);
  }
}
export const catalog = new Catalog();

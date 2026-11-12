export type Channel = 'direct' | 'airbnb' | 'vrbo' | 'booking' | 'block';

export interface Property {
  id: string;
  name: string;
  short: string;
  city: string;
  color: string;
  nightly_rate: number;
  max_guests: number;
  wifi: string;
  checkin_time: string;
  checkout_time: string;
  ical_token: string;
}

export interface Reservation {
  id: string;
  property_id: string;
  guest_name: string;
  channel: Channel;
  start_date: string;
  end_date: string;
  guests: number;
  total: number;
  notes: string;
  external_uid: string | null;
}

export interface Message {
  id: string;
  reservation_id: string;
  direction: 'in' | 'out' | 'note';
  body: string;
  sent_at: string;
  read: boolean;
}

export interface Template {
  id: string;
  name: string;
  body: string;
}

export interface ThreadSummary {
  reservation_id: string;
  last_body: string;
  last_direction: 'in' | 'out' | 'note';
  last_at: string;
  unread: number;
  count: number;
}

export interface ApiErrorBody {
  error: string;
  field?: string;
  conflict?: Reservation;
}

export const CHANNELS: { id: Channel; label: string; key: string }[] = [
  { id: 'direct', label: 'Direct', key: 'D' },
  { id: 'airbnb', label: 'Airbnb', key: 'A' },
  { id: 'vrbo', label: 'Vrbo', key: 'V' },
  { id: 'booking', label: 'Booking.com', key: 'B' },
  { id: 'block', label: 'Owner block', key: 'O' },
];

export const channelLabel = (c: Channel) => CHANNELS.find((x) => x.id === c)?.label ?? c;

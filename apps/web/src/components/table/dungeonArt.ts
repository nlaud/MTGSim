import type { CardDetail } from '../../generated/CardDetail';

/** Where a room is on a card image: left, top, right and bottom, in percent of the card. */
export type RoomBox = readonly [number, number, number, number];

/** The printed card of a dungeon, with where each of its rooms is on the image. */
export interface DungeonArt {
  printingId: string;
  boxes: readonly RoomBox[];
}

/**
 * Where the rooms are on the image of each dungeon card, by Oracle ID, in the order the card's
 * text lists the rooms. They were measured from the walls on the card images, so the venture
 * marker and the rooms a player may pick sit on the printed rooms. A dungeon that is not here
 * is drawn from its rooms instead.
 */
const ROOM_BOXES: Readonly<Record<string, readonly RoomBox[]>> = {
  '30d0398c-bf5a-4b30-936f-afdb5a109b4b': [
    [8.9, 14.8, 91.2, 21.1],
    [8.9, 22.7, 91.2, 28.8],
    [8.9, 30.4, 45.8, 44.2],
    [51.2, 30.4, 91.2, 44.2],
    [8.9, 45.8, 91.2, 52.0],
    [8.9, 53.6, 48.7, 67.5],
    [50.9, 53.6, 91.2, 67.5],
    [8.9, 69.2, 91.2, 75.1],
    [8.9, 76.8, 91.2, 86.5],
  ],
  '36b61021-72f0-4c22-a41d-9b2f093d7ca8': [
    [8.8, 20.1, 91.7, 30.1],
    [8.8, 31.7, 49.3, 41.3],
    [51.5, 31.7, 91.7, 41.3],
    [8.8, 43.1, 38.5, 56.6],
    [40.8, 43.1, 59.8, 56.6],
    [62.1, 43.1, 91.7, 56.6],
    [8.8, 58.2, 48.8, 71.9],
    [51.5, 58.2, 91.7, 71.9],
    [8.8, 73.5, 91.7, 91.0],
  ],
  '5c446a7f-0301-4343-b0df-146cf2db605b': [
    [8.8, 15.0, 91.4, 28.9],
    [8.8, 30.6, 49.1, 48.2],
    [51.3, 30.6, 91.4, 48.2],
    [8.8, 49.8, 33.0, 71.2],
    [35.6, 49.8, 64.6, 71.2],
    [67.1, 49.8, 91.4, 71.2],
    [8.8, 73.2, 91.4, 86.5],
  ],
  'd2ea2605-0ca0-4782-851d-e706bd0114e4': [
    [8.6, 15.3, 91.1, 28.5],
    [8.6, 30.4, 48.7, 48.1],
    [8.6, 49.7, 48.7, 67.5],
    [50.9, 30.4, 91.1, 67.5],
    [8.6, 69.2, 91.1, 86.7],
  ],
};

/**
 * The printed card of a dungeon with its rooms, or null when the dungeon has no image or its
 * rooms have not been measured, so the table draws the card from its rooms.
 */
export function dungeonArt(card: CardDetail | undefined, roomCount: number): DungeonArt | null {
  if (!card?.defaultPrintingId) return null;
  const boxes = ROOM_BOXES[card.oracleId];
  if (boxes?.length !== roomCount) return null;
  return { printingId: card.defaultPrintingId, boxes };
}

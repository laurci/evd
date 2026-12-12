import { PlaceKind, type Place } from "@evd/sdk";
import {
  Accessibility, Ambulance, Armchair, Baby, Banknote, BatteryCharging, Beer, Bike, Bus, Camera, Candy, Car, Caravan,
  Cigarette, Clapperboard, Coffee, Croissant, CupSoda, Dices, Disc3, DoorOpen, Drama, Droplets, Drum, FerrisWheel,
  Flag, FlameKindling, Gamepad2, Gift, GlassWater, Guitar, Hamburger, Headphones, Heart, HeartPulse, IceCreamCone,
  Info, Lock, MapPin, Martini, MicVocal, Mountain, Music, Palette, Piano, Pizza, Plane, Popcorn, Recycle,
  RollerCoaster, Salad, Sandwich, Shield, Shirt, ShoppingBag, ShowerHead, Sparkles, SquareParking, Speaker, Star,
  Store, Sun, Tent, TentTree, Ticket, Toilet, TrainFront, Trash2, TreePine, Trees, Trophy, Umbrella, Utensils,
  Volleyball, Waves, Wifi, Wine, type LucideIcon,
} from "lucide-react";

export interface PlaceIcon {
  /** Its name in Lucide, which is what the API stores. */
  name: string;
  label: string;
  Icon: LucideIcon;
  /** More words to find it by. */
  also?: string;
}

/** What the icon picker offers, in this order. To offer more, add them here. */
export const PLACE_ICONS: PlaceIcon[] = [
  { name: "music", label: "Music", Icon: Music, also: "stage concert" },
  { name: "mic-vocal", label: "Microphone", Icon: MicVocal, also: "stage singer karaoke" },
  { name: "guitar", label: "Guitar", Icon: Guitar, also: "stage rock band" },
  { name: "drum", label: "Drum", Icon: Drum, also: "stage band" },
  { name: "piano", label: "Piano", Icon: Piano, also: "stage keys" },
  { name: "disc-3", label: "Record", Icon: Disc3, also: "dj stage vinyl techno" },
  { name: "headphones", label: "Headphones", Icon: Headphones, also: "silent disco dj" },
  { name: "speaker", label: "Speaker", Icon: Speaker, also: "sound stage bass" },
  { name: "clapperboard", label: "Cinema", Icon: Clapperboard, also: "film movie" },
  { name: "drama", label: "Theatre", Icon: Drama, also: "masks comedy show" },
  { name: "palette", label: "Art", Icon: Palette, also: "workshop paint" },
  { name: "sparkles", label: "Sparkles", Icon: Sparkles, also: "lights glitter magic" },
  { name: "beer", label: "Beer", Icon: Beer, also: "bar drink" },
  { name: "wine", label: "Wine", Icon: Wine, also: "bar drink" },
  { name: "martini", label: "Cocktail", Icon: Martini, also: "bar drink martini" },
  { name: "cup-soda", label: "Soft drink", Icon: CupSoda, also: "bar soda juice" },
  { name: "coffee", label: "Coffee", Icon: Coffee, also: "cafe tea" },
  { name: "glass-water", label: "Water", Icon: GlassWater, also: "drink refill" },
  { name: "utensils", label: "Food", Icon: Utensils, also: "restaurant eat" },
  { name: "hamburger", label: "Burger", Icon: Hamburger, also: "food truck" },
  { name: "pizza", label: "Pizza", Icon: Pizza, also: "food truck" },
  { name: "sandwich", label: "Sandwich", Icon: Sandwich, also: "food" },
  { name: "salad", label: "Salad", Icon: Salad, also: "food vegan vegetarian" },
  { name: "croissant", label: "Bakery", Icon: Croissant, also: "food breakfast croissant" },
  { name: "popcorn", label: "Popcorn", Icon: Popcorn, also: "food snack" },
  { name: "ice-cream-cone", label: "Ice cream", Icon: IceCreamCone, also: "food dessert" },
  { name: "candy", label: "Sweets", Icon: Candy, also: "food candy" },
  { name: "shopping-bag", label: "Shop", Icon: ShoppingBag, also: "merch store" },
  { name: "shirt", label: "Merch", Icon: Shirt, also: "shop t-shirt clothes" },
  { name: "store", label: "Market", Icon: Store, also: "shop stall kiosk" },
  { name: "gift", label: "Gift", Icon: Gift, also: "sponsor prize" },
  { name: "banknote", label: "Cash", Icon: Banknote, also: "atm top up money" },
  { name: "door-open", label: "Entrance", Icon: DoorOpen, also: "gate exit door" },
  { name: "ticket", label: "Tickets", Icon: Ticket, also: "gate box office entrance" },
  { name: "lock", label: "Lockers", Icon: Lock, also: "storage cloakroom" },
  { name: "info", label: "Information", Icon: Info, also: "help desk" },
  { name: "tent", label: "Tent", Icon: Tent, also: "camping" },
  { name: "tent-tree", label: "Campsite", Icon: TentTree, also: "camping forest" },
  { name: "caravan", label: "Caravan", Icon: Caravan, also: "camping van" },
  { name: "flame-kindling", label: "Campfire", Icon: FlameKindling, also: "fire bonfire" },
  { name: "toilet", label: "Toilets", Icon: Toilet, also: "wc restroom" },
  { name: "shower-head", label: "Showers", Icon: ShowerHead, also: "camping wash" },
  { name: "droplets", label: "Tap", Icon: Droplets, also: "water wash" },
  { name: "recycle", label: "Recycling", Icon: Recycle, also: "cups return" },
  { name: "trash-2", label: "Bins", Icon: Trash2, also: "waste rubbish trash" },
  { name: "heart-pulse", label: "First aid", Icon: HeartPulse, also: "medic doctor health" },
  { name: "ambulance", label: "Ambulance", Icon: Ambulance, also: "medic emergency" },
  { name: "shield", label: "Security", Icon: Shield, also: "police safety" },
  { name: "accessibility", label: "Accessible area", Icon: Accessibility, also: "wheelchair" },
  { name: "baby", label: "Children", Icon: Baby, also: "kids family" },
  { name: "battery-charging", label: "Phone charging", Icon: BatteryCharging, also: "power battery" },
  { name: "wifi", label: "Wi-Fi", Icon: Wifi, also: "internet" },
  { name: "cigarette", label: "Smoking area", Icon: Cigarette },
  { name: "armchair", label: "Chill-out", Icon: Armchair, also: "lounge seating vip rest" },
  { name: "camera", label: "Photo spot", Icon: Camera, also: "picture viewpoint" },
  { name: "gamepad-2", label: "Games", Icon: Gamepad2, also: "arcade" },
  { name: "dices", label: "Board games", Icon: Dices, also: "dice casino" },
  { name: "ferris-wheel", label: "Ferris wheel", Icon: FerrisWheel, also: "ride fair" },
  { name: "roller-coaster", label: "Rides", Icon: RollerCoaster, also: "fair coaster" },
  { name: "volleyball", label: "Sports", Icon: Volleyball, also: "ball beach" },
  { name: "trophy", label: "Contest", Icon: Trophy, also: "prize competition" },
  { name: "square-parking", label: "Parking", Icon: SquareParking, also: "car park" },
  { name: "car", label: "Car", Icon: Car, also: "taxi drop-off parking" },
  { name: "bus", label: "Bus", Icon: Bus, also: "shuttle" },
  { name: "train-front", label: "Train", Icon: TrainFront, also: "station" },
  { name: "bike", label: "Bikes", Icon: Bike, also: "bicycle parking" },
  { name: "plane", label: "Plane", Icon: Plane, also: "airport airfield" },
  { name: "mountain", label: "Mountain", Icon: Mountain, also: "hike summit viewpoint" },
  { name: "tree-pine", label: "Pine", Icon: TreePine, also: "forest tree" },
  { name: "trees", label: "Park", Icon: Trees, also: "forest trees" },
  { name: "waves", label: "Lake", Icon: Waves, also: "beach water pool river swim" },
  { name: "sun", label: "Sun", Icon: Sun, also: "beach terrace" },
  { name: "umbrella", label: "Shelter", Icon: Umbrella, also: "shade rain" },
  { name: "star", label: "Star", Icon: Star, also: "vip" },
  { name: "heart", label: "Heart", Icon: Heart, also: "favourite love" },
  { name: "flag", label: "Flag", Icon: Flag, also: "meeting point" },
  { name: "map-pin", label: "Pin", Icon: MapPin, also: "other meeting point" },
];

const byName = new Map(PLACE_ICONS.map((icon) => [icon.name, icon]));

const KIND_ICONS: Record<PlaceKind, string> = {
  [PlaceKind.STAGE]: "music",
  [PlaceKind.BAR]: "beer",
  [PlaceKind.FOOD]: "utensils",
  [PlaceKind.SHOP]: "shopping-bag",
  [PlaceKind.ENTRANCE]: "door-open",
  [PlaceKind.CAMPING]: "tent",
  [PlaceKind.TOILETS]: "toilet",
  [PlaceKind.UNSPECIFIED]: "map-pin",
};

/** The place's own icon, or the usual one for its kind if it has none or we don't know it. */
export function iconOf({ icon, kind }: Pick<Place, "icon" | "kind">): PlaceIcon {
  const found = byName.get(icon ?? "") ?? byName.get(KIND_ICONS[kind]) ?? PLACE_ICONS.at(-1);
  if (!found) throw new Error("no place icons");
  return found;
}

export function searchIcons(query: string): PlaceIcon[] {
  const words = query.trim().toLowerCase().split(/\s+/);
  return PLACE_ICONS.filter(({ name, label, also = "" }) => {
    const text = `${name} ${label} ${also}`.toLowerCase();
    return words.every((word) => text.includes(word));
  });
}

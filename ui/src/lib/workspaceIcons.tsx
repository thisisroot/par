import {
  BookOpen,
  Briefcase,
  Camera,
  Cloud,
  Code2,
  Coffee,
  Compass,
  Film,
  Flame,
  Folder,
  Gamepad2,
  Globe,
  GraduationCap,
  Heart,
  Home,
  Leaf,
  LineChart,
  Moon,
  Music,
  Palette,
  Rocket,
  Shield,
  ShoppingBag,
  Sparkles,
  Star,
  Sun,
  Terminal,
  Users,
  Wallet,
  Wrench
} from "lucide-solid";

export const WORKSPACE_ICON_IDS = [
  "home",
  "briefcase",
  "code",
  "globe",
  "book",
  "sparkles",
  "flame",
  "compass",
  "folder",
  "graduation",
  "heart",
  "music",
  "camera",
  "film",
  "gamepad",
  "shopping",
  "wallet",
  "chart",
  "rocket",
  "shield",
  "star",
  "sun",
  "moon",
  "cloud",
  "coffee",
  "leaf",
  "palette",
  "wrench",
  "terminal",
  "users"
] as const;

export type WorkspaceIconId = (typeof WORKSPACE_ICON_IDS)[number];

export function WorkspaceIcon(props: { name: string; size?: number; class?: string }) {
  const s = () => props.size ?? 15;
  const render = () => {
    switch (props.name) {
      case "home": return <Home size={s()} class={props.class} />;
      case "briefcase": return <Briefcase size={s()} class={props.class} />;
      case "code": return <Code2 size={s()} class={props.class} />;
      case "globe": return <Globe size={s()} class={props.class} />;
      case "book": return <BookOpen size={s()} class={props.class} />;
      case "sparkles": return <Sparkles size={s()} class={props.class} />;
      case "flame": return <Flame size={s()} class={props.class} />;
      case "compass": return <Compass size={s()} class={props.class} />;
      case "folder": return <Folder size={s()} class={props.class} />;
      case "graduation": return <GraduationCap size={s()} class={props.class} />;
      case "heart": return <Heart size={s()} class={props.class} />;
      case "music": return <Music size={s()} class={props.class} />;
      case "camera": return <Camera size={s()} class={props.class} />;
      case "film": return <Film size={s()} class={props.class} />;
      case "gamepad": return <Gamepad2 size={s()} class={props.class} />;
      case "shopping": return <ShoppingBag size={s()} class={props.class} />;
      case "wallet": return <Wallet size={s()} class={props.class} />;
      case "chart": return <LineChart size={s()} class={props.class} />;
      case "rocket": return <Rocket size={s()} class={props.class} />;
      case "shield": return <Shield size={s()} class={props.class} />;
      case "star": return <Star size={s()} class={props.class} />;
      case "sun": return <Sun size={s()} class={props.class} />;
      case "moon": return <Moon size={s()} class={props.class} />;
      case "cloud": return <Cloud size={s()} class={props.class} />;
      case "coffee": return <Coffee size={s()} class={props.class} />;
      case "leaf": return <Leaf size={s()} class={props.class} />;
      case "palette": return <Palette size={s()} class={props.class} />;
      case "wrench": return <Wrench size={s()} class={props.class} />;
      case "terminal": return <Terminal size={s()} class={props.class} />;
      case "users": return <Users size={s()} class={props.class} />;
      default: return <Briefcase size={s()} class={props.class} />;
    }
  };
  return <>{render()}</>;
}

export interface GroupColorDef {
  id: string;
  label: string;
  dark: string;
  light: string;
}

export const GROUP_COLORS: ReadonlyArray<GroupColorDef> = [
  { id: "blue", label: "Blue", dark: "#74b9ff", light: "#1d5fa8" },
  { id: "teal", label: "Teal", dark: "#56d4c8", light: "#0e746d" },
  { id: "mint", label: "Mint", dark: "#6ee09e", light: "#1b7a44" },
  { id: "amber", label: "Amber", dark: "#f6bd60", light: "#a85d0b" },
  { id: "coral", label: "Coral", dark: "#f28482", light: "#b93836" },
  { id: "rose", label: "Rose", dark: "#f28ab2", light: "#ad2b63" },
  { id: "lavender", label: "Lavender", dark: "#b89aff", light: "#5c3ab8" },
  { id: "silver", label: "Silver", dark: "#b8c3d4", light: "#4d5c73" }
];

export function groupColorHex(id: string, theme: "dark" | "light"): string {
  const found = GROUP_COLORS.find((c) => c.id === id) ?? GROUP_COLORS[0];
  return theme === "light" ? found.light : found.dark;
}

import { Bell, BellRing, Hash, Mail, MessageCircle, Monitor, Send, Smartphone, Webhook, Grid2x2, Radio } from "lucide-react";
import type { ReactNode } from "react";

const ICONS: Record<string, (size: number) => ReactNode> = {
  desktop: (s) => <Monitor size={s} />,
  telegram: (s) => <Send size={s} />,
  discord: (s) => <MessageCircle size={s} />,
  slack: (s) => <Hash size={s} />,
  email: (s) => <Mail size={s} />,
  smtp: (s) => <Mail size={s} />,
  ntfy: (s) => <BellRing size={s} />,
  gotify: (s) => <Bell size={s} />,
  pushover: (s) => <Smartphone size={s} />,
  matrix: (s) => <Grid2x2 size={s} />,
  webhook: (s) => <Webhook size={s} />,
};

export function channelIcon(kind: string, size = 15): ReactNode {
  return (ICONS[kind] ?? ((s: number) => <Radio size={s} />))(size);
}

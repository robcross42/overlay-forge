import { LocalLlmChat as LocalChat } from "../app/LocalLlmChat";
import type { BrowserClient } from "./client";

export function LocalLlmChat({ client, csrf }: { client: BrowserClient; csrf: string }) {
  return <LocalChat sendMessage={messages => client.localChat(csrf, messages)} />;
}

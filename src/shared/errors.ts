export function errorMessage(cause: unknown, fallback: string): string {
  return typeof cause === "string" ? cause : fallback;
}

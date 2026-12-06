import type { UiCommand, UiEvent } from "./protocol";

/** WebSocket to the Dixie core with automatic reconnect. */
export class Connection {
  private ws: WebSocket | null = null;
  private retryMs = 500;

  constructor(
    private readonly url: string,
    private readonly onEvent: (ev: UiEvent) => void,
    private readonly onLink: (up: boolean) => void,
  ) {
    this.open();
  }

  send(cmd: UiCommand): void {
    if (this.ws?.readyState === WebSocket.OPEN) this.ws.send(JSON.stringify(cmd));
  }

  private open(): void {
    const ws = new WebSocket(this.url);
    this.ws = ws;
    ws.onopen = () => {
      this.retryMs = 500;
      this.onLink(true);
    };
    ws.onmessage = (m) => {
      try {
        this.onEvent(JSON.parse(m.data as string) as UiEvent);
      } catch (e) {
        console.warn("bad event", e);
      }
    };
    ws.onclose = () => {
      this.onLink(false);
      setTimeout(() => this.open(), this.retryMs);
      this.retryMs = Math.min(this.retryMs * 2, 5000);
    };
  }
}

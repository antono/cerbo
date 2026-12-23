/**
 * Messages written while the agent works: they wait, oldest first, per
 * session, and go out one by one as each turn ends.
 */

import { addContext } from './composer';
import type { Attachment } from './attachments';
import type { PageRef, SessionState } from './types';

export interface QueuedMessage {
  id: number;
  text: string;
  context: PageRef[];
  /** The files that go with the message. */
  attachments?: Attachment[];
}

export type MessageQueues = Readonly<Record<string, readonly QueuedMessage[]>>;

/** Add `message` at the end of the queue of `session`. */
export function enqueue(queues: MessageQueues, session: string, message: QueuedMessage): MessageQueues {
  return { ...queues, [session]: [...(queues[session] ?? []), message] };
}

/** Put `message` back at the head of the queue of `session` (its send failed). */
export function requeue(queues: MessageQueues, session: string, message: QueuedMessage): MessageQueues {
  return { ...queues, [session]: [message, ...(queues[session] ?? [])] };
}

/** Remove one message; the session's entry goes when it empties. */
export function unqueue(queues: MessageQueues, session: string, id: number): MessageQueues {
  const rest = (queues[session] ?? []).filter((m) => m.id !== id);
  return rest.length ? { ...queues, [session]: rest } : dropQueue(queues, session);
}

/** Forget the whole queue of `session`. */
export function dropQueue(queues: MessageQueues, session: string): MessageQueues {
  if (!(session in queues)) return queues;
  const { [session]: _gone, ...rest } = queues;
  return rest;
}

/** Move the queue of `from` behind whatever `to` already holds (a resumed session got a new id). */
export function moveQueue(queues: MessageQueues, from: string, to: string): MessageQueues {
  if (from === to || !queues[from]?.length) return queues;
  const moved = queues[from];
  return { ...dropQueue(queues, from), [to]: [...(queues[to] ?? []), ...moved] };
}

/**
 * Whether a new message must wait: the agent is busy with a turn or still
 * starting, or older messages are still waiting (the order is kept).
 */
export function mustQueue(state: SessionState | null, waiting: number): boolean {
  return state === 'working' || state === 'starting' || waiting > 0;
}

/**
 * Text and context to put back in the composer from messages taken off the
 * queue: their texts in order, then what was already typed; their context,
 * without duplicates; their files.
 */
export function restoreDraft(
  messages: readonly QueuedMessage[],
  typed: string,
): { text: string; context: PageRef[]; attachments: Attachment[] } {
  const text = [...messages.map((m) => m.text), typed].filter((t) => t.trim()).join('\n\n');
  let context: PageRef[] = [];
  for (const ref of messages.flatMap((m) => m.context)) context = addContext(context, ref);
  return { text, context, attachments: messages.flatMap((m) => m.attachments ?? []) };
}

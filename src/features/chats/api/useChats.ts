import { useQuery } from '@tanstack/react-query';
import { ipc, CMD } from '@/shared/tauri';
import { chatIndexSchema, chatTranscriptSchema, type ChatSession } from './chats.schema';

/** Every AI chat this machine keeps locally, newest first. The index scans five
 * different stores, so it is cached for a minute rather than polled hard. */
export function useChatIndex() {
  return useQuery({
    queryKey: ['chats', 'index'],
    queryFn: () => ipc(CMD.CHAT_INDEX, undefined, chatIndexSchema),
    staleTime: 60_000,
    refetchInterval: 60_000,
    retry: false,
  });
}

/** One conversation, read only when it is opened. */
export function useChatTranscript(session: ChatSession | null) {
  const tool = session?.tool ?? '';
  const id = session?.id ?? '';
  return useQuery({
    queryKey: ['chats', 'transcript', tool, id],
    queryFn: () => ipc(CMD.CHAT_TRANSCRIPT, { tool, id }, chatTranscriptSchema),
    enabled: session != null,
    staleTime: 60_000,
    retry: false,
  });
}

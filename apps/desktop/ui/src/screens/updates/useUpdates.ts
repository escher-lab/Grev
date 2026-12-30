// What is known of new versions of Grev, for every place that speaks of them.

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { keys, useEngine } from "../../app/context";
import type { Engine } from "../../engine";

/** What is known of new versions. Null where there are none to look for. */
export function useUpdates() {
  const engine = useEngine();
  return useQuery({ queryKey: keys.updates, queryFn: () => engine.updates() });
}

/** Something that changes what is known of them. It is asked for anew afterwards, as the app may
 * have found something by itself meanwhile. */
export function useUpdatesChange<Given = void>(
  change: (engine: Engine, given: Given) => Promise<unknown>,
  onError?: (error: unknown) => void,
) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (given: Given) => change(engine, given),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: keys.updates }),
    onError,
  });
}

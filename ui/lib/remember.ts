/** The last result, until something else is asked. For lists that take a while
 * to work out and that most changes leave as they were. */
export function remember<Args extends unknown[], Result>(
  make: (...args: Args) => Result,
) {
  let last: { args: Args; result: Result } | undefined;
  return (...args: Args) => {
    if (!last || args.some((arg, i) => arg !== last!.args[i]))
      last = { args, result: make(...args) };
    return last.result;
  };
}

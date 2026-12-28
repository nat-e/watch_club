/** A language's flag, if it has one, and its name, on one line. */
export function LanguageName({name, flag}: {name: string; flag?: string}) {
  return (
    <span className="flex min-w-0 items-center gap-2">
      {flag !== undefined && (
        <span aria-hidden="true" className="text-base leading-none">
          {flag}
        </span>
      )}
      <span className="truncate">{name}</span>
    </span>
  );
}

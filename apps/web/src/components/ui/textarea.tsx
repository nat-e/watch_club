import { cn } from "cn"
import * as React from "react"

function Textarea({ className, ...props }: React.ComponentProps<"textarea">) {
  return (
    <textarea
      data-slot="textarea"
      className={cn(
        // The Phoenix app's field
        "flex field-sizing-content min-h-control-lg w-full resize-y rounded-control border border-input bg-background px-group py-related text-base text-foreground transition-[border-color,box-shadow,color] outline-none placeholder:text-subtle-foreground md:text-sm focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-focus-ring disabled:pointer-events-none disabled:cursor-not-allowed disabled:border-border-subtle disabled:text-disabled-foreground disabled:placeholder:text-disabled-foreground aria-invalid:not-focus-visible:border-destructive-border aria-invalid:not-focus-visible:ring-2 aria-invalid:not-focus-visible:ring-destructive-ring",
        className
      )}
      {...props}
    />
  )
}

export { Textarea }

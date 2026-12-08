import { Input as InputPrimitive } from "@base-ui/react/input"
import { cn } from "cn"
import * as React from "react"

function Input({ className, type, ...props }: React.ComponentProps<"input">) {
  return (
    <InputPrimitive
      type={type}
      data-slot="input"
      className={cn(
        // The Phoenix app's field
        "h-control-md w-full min-w-0 rounded-control border border-input bg-background px-group py-related text-base text-foreground transition-[border-color,box-shadow,color] outline-none placeholder:text-subtle-foreground md:text-sm focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-focus-ring disabled:pointer-events-none disabled:cursor-not-allowed disabled:border-border-subtle disabled:text-disabled-foreground disabled:placeholder:text-disabled-foreground aria-invalid:not-focus-visible:border-destructive-border aria-invalid:not-focus-visible:ring-2 aria-invalid:not-focus-visible:ring-destructive-ring file:mr-3 file:inline-flex file:h-7 file:border-0 file:bg-transparent file:px-0 file:text-sm file:font-semibold file:text-foreground disabled:file:text-disabled-foreground",
        className
      )}
      {...props}
    />
  )
}

export { Input }

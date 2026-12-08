import { mergeProps } from "@base-ui/react/merge-props"
import { useRender } from "@base-ui/react/use-render"
import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "cn"

// The Phoenix app's badge: a bordered pill, tinted by its variant
const badgeVariants = cva(
  "inline-flex size-fit shrink-0 items-center justify-center gap-tight overflow-hidden rounded-full border font-semibold whitespace-nowrap [&>svg]:pointer-events-none",
  {
    variants: {
      variant: {
        default: "border-primary-border bg-primary-subtle text-primary",
        highlight: "border-highlight-border bg-highlight-subtle text-highlight",
        secondary: "border-border bg-secondary text-foreground",
        success: "border-success-border bg-success-subtle text-success",
        muted: "border-border-subtle bg-background text-muted-foreground",
        destructive:
          "border-destructive-border bg-destructive-subtle text-destructive",
      },
      size: {
        sm: "px-related py-0.5 text-xs [&>svg]:size-3",
        default: "px-related py-0.5 text-sm [&>svg]:size-3.5",
        lg: "px-related py-tight text-sm",
      },
    },
    defaultVariants: {
      variant: "default",
      size: "default",
    },
  }
)

function Badge({
  className,
  variant = "default",
  size = "default",
  render,
  ...props
}: useRender.ComponentProps<"span"> & VariantProps<typeof badgeVariants>) {
  return useRender({
    defaultTagName: "span",
    props: mergeProps<"span">(
      {
        className: cn(badgeVariants({ variant, size }), className),
      },
      props
    ),
    render,
    state: {
      slot: "badge",
      variant,
    },
  })
}

export { Badge, badgeVariants }

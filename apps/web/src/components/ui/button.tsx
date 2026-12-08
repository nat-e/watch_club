import { Button as ButtonPrimitive } from "@base-ui/react/button"
import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "cn"

// The Phoenix app's button: its variants, sizes and states, on the shared tokens. The focus shows
// as the page's outline, from index.css
const buttonVariants = cva(
  "group/button inline-flex shrink-0 items-center justify-center rounded-control border bg-clip-padding font-semibold whitespace-nowrap transition duration-150 select-none active:shadow-none disabled:pointer-events-none disabled:cursor-not-allowed disabled:opacity-40 disabled:shadow-none aria-busy:cursor-progress [&_svg]:pointer-events-none [&_svg]:shrink-0",
  {
    variants: {
      variant: {
        default:
          "border-transparent bg-primary text-primary-foreground hover:bg-primary-hover active:bg-primary-active",
        highlight:
          "border-highlight-border bg-highlight-subtle text-highlight hover:border-highlight hover:text-highlight-hover active:border-highlight-border active:text-highlight",
        secondary:
          "border-border bg-secondary text-foreground hover:bg-accent active:bg-pressed aria-expanded:bg-accent",
        ghost:
          "border-transparent bg-transparent text-muted-foreground hover:bg-accent hover:text-foreground active:bg-pressed aria-expanded:bg-accent aria-expanded:text-foreground",
        // A ghost button over an image or a video, with a translucent hover
        overlay:
          "border-transparent bg-transparent text-muted-foreground hover:bg-white/10 hover:text-foreground active:bg-white/20",
        destructive:
          "border-transparent bg-destructive text-destructive-foreground hover:bg-destructive-hover active:bg-destructive-active",
      },
      size: {
        default:
          "h-control-md gap-related px-group text-sm [&_svg:not([class*='size-'])]:size-icon",
        sm: "h-control-sm gap-tight px-group text-xs [&_svg:not([class*='size-'])]:size-icon",
        lg: "h-control-lg gap-related px-cluster text-base [&_svg:not([class*='size-'])]:size-icon",
        // Smaller than the Phoenix app's sizes, for a field's own buttons, such as Clear
        "icon-xs": "size-6 [&_svg:not([class*='size-'])]:size-3.5",
        "icon-sm": "size-control-sm [&_svg:not([class*='size-'])]:size-icon-sm",
        icon: "size-control-md [&_svg:not([class*='size-'])]:size-icon",
        "icon-lg": "size-control-lg [&_svg:not([class*='size-'])]:size-icon-lg",
      },
      // The brand's glow, rare: for the one action that matters most on a screen, such as Play
      emphasis: {
        true: "shadow-glow",
        false: "",
      },
    },
    defaultVariants: {
      variant: "default",
      size: "default",
      emphasis: false,
    },
  }
)

function Button({
  className,
  variant = "default",
  size = "default",
  emphasis = false,
  ...props
}: ButtonPrimitive.Props & VariantProps<typeof buttonVariants>) {
  return (
    <ButtonPrimitive
      data-slot="button"
      className={cn(buttonVariants({ variant, size, emphasis, className }))}
      {...props}
    />
  )
}

export { Button, buttonVariants }

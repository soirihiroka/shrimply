export type StudioTemplate = {
  projectName: string;
  entry: string;
  files: Record<string, string>;
};

export const rawStudioTemplates: Record<string, StudioTemplate> = {
  animation: {
    projectName: "ebi-animation",
    entry: "main.ebi",
    files: {
      "main.ebi": `import "./theme" as theme

bg(theme.background)
type DotStyle = { fill: Color, radius: Length, }

let dot_style: DotStyle = reflect({ fill = theme.accent, radius = 28pt, })
let repetitions: Number = reflect(2)

fn make_dot(identity: String, appearance: DotStyle): Element {
    return Box(
        id = identity,
        fill = appearance.fill,
        position = [-30%, 0%],
        width = 2 * appearance.radius,
        height = 2 * appearance.radius,
        radius = "full",
        x_align = Align.Center,
        y_align = Align.Center,
    )
}

let title = <Text position={[0%, -26%]} font_size={32pt} font_weight={700} fill={theme.ink}>Hello from Ebi</Text>
let marker = make_dot("marker", dot_style)

Animation(children = [title])
marker.fade_in(duration = 250ms)
repeat repetitions {
    marker.move_to([30%, 0%], duration = 700ms, ease = "smooth")
    marker.move_to([-30%, 0%], duration = 700ms, ease = "smooth")
}
wait(500ms)
`,
      "theme.ebi": `let background: Color = Color("dark4")
let ink: Color = Color("light1")
let accent: Color = Color("orange3")
`,
    },
  },
  presentation: {
    projectName: "ebi-presentation",
    entry: "main.ebi",
    files: {
      "main.ebi": `import "./theme" as theme

bg(theme.background)
let accent: Color = reflect(theme.accent)

let heading = <Text position={[0%, -4%]} font_size={52pt} font_weight={700} fill={theme.ink}>Ebi Presentations</Text>
let rule = Box(
    width = 180pt,
    height = 6pt,
    radius = "full",
    fill = accent,
    position = [0%, 8%],
    x_align = Align.Center,
    y_align = Align.Center,
)
let first = <Text position={[0%, -2%]} font_size={26pt} font_weight={600} fill={accent}>1. Elements persist across pages</Text>
let second = <Text position={[0%, 12%]} font_size={26pt} font_weight={600} fill={theme.secondary}>2. Move or transform what stays on screen</Text>
let third = <Text position={[0%, 26%]} font_size={26pt} font_weight={600} fill={theme.success}>3. Layer new details at each page() stop</Text>

heading.write(duration = 650ms)
rule.fade_in(duration = 300ms)
page()

heading.move_to([0%, -30%], duration = 450ms, ease = "smootherstep")
rule.move_to([0%, -20%], duration = 450ms, ease = "smootherstep")
first.fade_in(duration = 350ms)
page()

second.fade_in(duration = 350ms)
page()

third.fade_in(duration = 350ms)
page()
`,
      "theme.ebi": `let background: Color = Color("dark4")
let ink: Color = Color("light1")
let accent: Color = Color("blue2")
let secondary: Color = Color("orange2")
let success: Color = Color("green2")
`,
    },
  },
  data: {
    projectName: "ebi-data-chart",
    entry: "main.ebi",
    files: {
      "main.ebi": `import "./theme" as theme

bg(theme.background)
type Sample = { id: String, rank: Number, value: Number, }

let samples = read<List<Sample>>("data/samples.csv")
let bar_color: Color = reflect(theme.accent)

for sample in samples {
    let bar = Box(
        id = sample.id,
        width = sample.value * 1pt,
        height = 36pt,
        radius = 8pt,
        fill = bar_color,
        position = [0%, (sample.rank * 22 - 22) * 1%],
        x_align = Align.Center,
        y_align = Align.Center,
    )
    bar.fade_in(duration = 250ms)
}
wait(1s)
`,
      "theme.ebi": `let background: Color = Color("dark4")
let accent: Color = Color("blue2")
`,
      "data/samples.csv": `id,rank,value
north,0,220
central,1,360
south,2,290
`,
    },
  },
};

I want version 0.2.0 to be the first version I'll invite to use publicly, for this I have a few requirements:
0. Adding a "phase changes" option near the spectrum options that shows how the current EQ setting would affect the phase. We already have something similar for the all-pass filter.
1. Let's ignore for now the step 4 features. Many of them are Pro-Q 4 unique premium features and not commonly used EQ features. We'll try to implement them for v0.3.0.
2. The visuals need to be prettier, which implies the following:
    - Choosing a better font. The one we have is not bad, but I'd like to try something else. It would still need to have a free license.
    - Adding better icons. Some of what we have is good, some isn't that great. A problem with the UI is that everything is spelled bluntly. I think it's good to have descriptive text labels but maybe not everywhere, some thing are obvious enough to have only an icon, and even the labels that have text could be made prettier with an extra icon at the start or end of the text. Maybe I could make some vector icons for the plugin myself, or we could just find free licensed icons online.
    - Making a logo: I think I'll just make it myself, probably as vector graphics.
    - Adding static assets: There are some parts of the UI that make me wonder if I could make them prettier by simply making a custom asset for them rather than just drawing a solid shape, this goes for buttons, backgrounds, bars, etc.. You would need to give me some direction as to the format and requirements of these assets. I'd like to make them rasterized so I can paint them instead of using vector graphics, but I know that wouldn't be wise because of scaling.
3. After we have a logo and we replace the top left label with our logo, I want it to be clickable and show a little "about" window with information such as:
    - Thanks for using this plugin
    - You can find the source code here: github link
    - Made by: me and my robot friend
    - No updates available (yes, an update checker would be nice. a little bit of networking to check the releases on github would suffice, i think)
    - License
4. We need to do some testing, I envision two kinds of tests mainly:
    - Audio engineering/integrity tests: Tests that confirm that the plugin doesn't create any artifacts and actually applies the audio transformations that it claims to apply. I was going to ask you to parse through Dan Worral's videos to find ideas for tests since he's great at finding problems in plugins, but I don't know if you can do that. You get the gist of it anyway.
    - Performance tests: I ran a test on REAPER, made 3 tracks -- one for each plugin -- and placed 10 instances of Pequliar, 10 instances of ReaEQ (REAPER's EQ plugin) and 10 instances of JS ReEQ (unofficial enhancement over REAPER's EQ plugin), all of the instances with the same EQ settings (one bell at 400hz and 6db). I then made a fourth track with an audio file coming from it and sent it to all other tracks. Pequliar's CPU usage averaged around 0.31%, JS ReEQ averaged at 0.84% and ReEQ averaged at 0.04%. These results show two things: Pequliar is already more capable AND performs way better than JS ReEQ, which has been my preferred EQ plugin to date. The other thing is that it's still around 8 times slower than the default EQ plugin. Of course, REAPER's default EQ plugin has a much simpler and better integrated UI, but I still find this concerning.
5. I can't think of anything else, maybe you can suggest something I've missed.

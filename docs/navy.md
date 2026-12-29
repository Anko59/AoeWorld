# Rivers and navy

River and lake banks now receive deterministic shore fish, including narrow
channels. Villagers work from a reachable adjacent bank. Channel fish require a
two-tile wet cross and remain ship-only resources. Placement is generation
recipe 5; regenerate local map packages instead of reading an older recipe.

A Dock needs a free 3×3 footprint crossing dry land and navigable river, lake or
sea water. Its water perimeter trains Fishing Ships and Transport Ships in the
Dark Age and the first tier of every warship line from Feudal Age.

Select up to 20 land units and right-click an owned Transport Ship. Saracens
carry 40. The imported DE catalogue gives object 545 a garrison of 20 and
the Saracen passive doubles attribute 2. Neither Careening (374) nor Dry
Dock (375) changes capacity or speed. Both add pierce armour. The
board cursor and **Board Transport Ship** hint identify the target. Units and
ship meet at the nearest reachable land shore; boarding happens on arrival,
not at order time. The ship shows its passenger count both above the hull and
in the selection panel. Passengers leave the map and stop providing vision or
accepting orders. Select the loaded ship and right-click a dry shore to sail
there and unload, or choose **Unload passengers** and then the shore. Explicit
Move and Ctrl-queued Move retain ordinary movement behavior. Ownership,
capacity and landing terrain are authoritative. Sinking a loaded transport
kills its cargo. A new Move or Stop cancels a pending rendezvous.
A second group called to a ship joins those still on their way when there is
room for both; a soldier who dies on the way does not keep the others waiting.
Transport orders use the ordinary Rust and Python SDKs too. Boarding
examines at most 4,096 land/water states and chooses the shortest combined
approach with one boarding transition. Landing takes the nearest of the water
tiles beside the chosen shore where no other ship rests, however far away the
ship is. Subsequent movement uses the normal incremental route scheduler. This is one crossing order, not a
persistent automatic ferry route.

Every water tile is navigable by ships, including coastal shallows and the
marsh-textured narrow streams that land units can wade through. Ships use
water navigation, including diagonal bank-corner checks and
Dock footprint blocking. Galleys fire at ships and reachable shore targets.
Fire ships attack at short range. Demolition hulls detonate once and disappear;
their blast damages nearby enemy units and buildings.

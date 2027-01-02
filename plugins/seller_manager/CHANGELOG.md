# Changelog

## 0.1.13

- The permissions now name the services the plugin calls by itself: Coupang, Naver, and the sites that tell the exchange rates and the address your stores are called from. Suppliers and their pages are still the addresses you give.

## 0.1.12

- Updates now come in by themselves while a store is connected. Before, reading the store's key every minute made the plugin look in use, so a new version waited until you restarted the app.

## 0.1.11

- When Naver does not take the secret or the application ID, you are told which one is wrong and to copy it again. Before, it only said that Naver did not take it.

## 0.1.10

- The pictures beside the Naver steps are Naver's own pages now, with a number on each place to press.
- Two things those pages ask for were missing from the steps: “추가” (add) after typing the address, and the tick about token rules before “등록” (register).

## 0.1.9

- A product has a brand. It goes to both marketplaces, and one you set at the store stays as it is.
- Coupang gets up to 100 letters of search words. The ones that do not fit are shown while you write and after you send, and go once there is room.
- For Naver, ask the buyer to write something with the order, such as a name to engrave, and sell add-ons next to the product. Both come along with products brought from Naver.
- Orders of one product share its cost, whatever the buyer wrote. Add-ons have a cost of their own.
- Add your notice images once, and they end the detail page of every product you send.

## 0.1.8

- The pictures beside the Coupang steps follow Coupang's own pages: the same menus, buttons and boxes in the same order. A button under them opens Coupang's guide with the real pages.
- No website? The step has the address Coupang accepts in its place, ready to copy.
- When this computer's address changes, you are shown where to add it after the ones already there.
- Renewing Coupang values shows the button to press, and says from when it works.
- When Coupang does not take a new address or a renewed value yet, you are told it can take up to 30 minutes.

## 0.1.7

- Connecting a store is one thing to do at a time, beside a picture of the marketplace's own page with the same numbers.
- Paste what you copied into one box, in any order. It tells which value is which, and says when the hidden dots or only a part was copied.
- Leave in the middle and go on later from the same step, even after closing the app.
- New Coupang values that do not work yet are kept and tried again, and you are told once the store is connected.
- Renewing Coupang values before the old ones run out keeps the connection you have until the new values work.
- When only this computer's address changed, you are asked for the address and nothing else.
- After connecting, see how many orders the last 7 days had.
- Rename a store at any time.
- A product deleted at the store still shows as deleted when listing it again was cut off.

## 0.1.6

- See what each store says of a product: on sale, stopped, sold out, waiting, or deleted. The list and the product follow changes made at the store.
- Stop selling a product and sell it again without leaving the app. At Coupang the options stopped here start again, and you are asked before any other does.
- List a product now and start selling later. Naver products are stopped right after they are listed, and Coupang products are saved without asking for approval.
- Preview a product the way buyers see it before you list it.
- Open the product page at the store from the list and from the product.
- See and change what is sent along: tax, delivery to Jeju and remote islands, and barcodes.
- Connecting a store explains each step of getting the keys and what Coupang needs beforehand.
- List products at Coupang without a Naver store. Choose once where their photos go up: your own image hosting, connected over FTP or by pasting the addresses, or a connected Naver store. The hosting password stays in this computer's secret store.
- Write your WING ID when you connect Coupang.
- The check before listing shows the delivery fee you just wrote, and says that the service phone number is public.
- A product deleted at the store can be listed again as a new one.

## 0.1.5

- In a narrow window, orders, products and sales by item are shown as cards, so product names are no longer cut into pieces.
- The monthly table fits more stores in a narrow window. When it still does not fit, a shade at the edge shows that there is more to scroll to.
- Stores come in the same order in the monthly table as in the buttons above it.
- Order sheets for each supplier, and sales by item, show which store each line belongs to.
- Numbers no longer run into their unit, such as `韩元` or `days`.
- After listing a product, options are mentioned only when there are any, and one photo is "1 photo".
- In Japanese, the exchange rate is written with ₩ like every other amount.

## 0.1.4

- The back and forward buttons of the app (`⌘[` `⌘]`) now go through the tabs and details you open here. When you come back from another screen, the plugin opens where you left it. This works from tting-task-manager 0.1.174.

## 0.1.3

- See the money of every store together, of one store, or of the stores you pick.
- Options can be made from two things at once, such as color and size. Write the values and the list is made for you.
- Every form of Naver option can be moved to Coupang. What cannot be moved is said before you start.
- Search words go to both marketplaces, and can be suggested for you.
- Certificates are asked for in categories that need them.
- Say how many days an order takes to leave, as Coupang shows its buyers.
- Sending a product again changes only what you changed here. Options, stock and search words set at the store stay, and a change that cannot be sent is said instead of being dropped.
- Return fees at Coupang are no longer counted twice when delivery is paid.
- When Coupang turns a product down, you see which option is wrong and why.

## 0.1.2

- Several stores of one marketplace are kept apart: each Coupang store has its own WING ID and its own ads reports, and each Naver store its own daily ads.
- Orders, tracking numbers and items show which store they came from.
- What is left of the money is shown for every store, with a total.
- Two stores of one marketplace no longer get the same name: the second one is numbered.
- With two or more Coupang stores connected, their WING IDs are asked again once.

## 0.1.1

- Can be installed on tting-os 0.1.0 and later.

## 0.1.0

- Connect your Naver Smart Store and Coupang with your own API keys. The keys stay in the app's encrypted storage on this computer.
- See which address to register with each marketplace, and what went wrong when a key does not work.
- Get a notice when a connection breaks or a Coupang key is about to end.
- Listings: read a supplier's page to see your cost and what is left, write a product once and list it on Naver and Coupang, or move products from Naver to Coupang with new prices.
- Detail pages: turn photos into a page with words, change its parts, save it as an image, and replace the page of a product on sale. Foreign words in photos can be changed to Korean.
- Sales: gather the orders of both marketplaces, make order sheets for each supplier, send tracking numbers, and see what is left after fees, costs and ads.

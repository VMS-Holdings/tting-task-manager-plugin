# Changelog

## 0.3.2

- The permissions now name the services the plugin calls by itself: Channel Talk, Domeggook, 1688 and the sites that tell the exchange rates, beside your stores and the addresses you give.
- The access key of a store or a help desk goes to that service only, also when it answers that it has moved.

## 0.3.1

- When Shopify refuses a store, Shop now tells why: the app is not installed in that store yet, or the app and the store are in different Shopify organizations. Both used to say that the key was wrong.
- Updates now come in by themselves while inquiries are collected from a help desk or a mailbox. Before, reading its key every few minutes made Shop look in use, so a new version waited until you restarted the app.

## 0.3.0

- Shop has a place of its own in tting-os: an icon in the Dock, its own window and a widget. The widget counts what waits for you: orders to buy, orders to ship, inquiries to answer, and orders or listings that need a look. It shows numbers only, never a buyer.
- The app's AI can now read and change what you set once as well: the base currency and the rates you see, how prices are made, what runs by itself, stores, shipping methods and rules, places to collect from, and where inquiries come from. Keys and passwords stay with you: the AI can neither read nor type them.
- Turning on a store or an automatic job, removing anything, changing how long contacts are kept, and saving the address where you answer inquiries show a card first, as on the screen.
- An open window or form now shows at once what the AI changes, and keeps what you typed. Saving a form keeps what was changed elsewhere in the meantime.
- Deleting a shipping rule asks first.

## 0.2.1

- The back and forward buttons of the app (`⌘[` `⌘]`) now go through the tabs and details you open here. When you come back from another screen, the plugin opens where you left it. This works from tting-task-manager 0.1.174.

## 0.2.0

- The app's AI can now do what the screens do: register suppliers, put products in the pool, change options and stock, list products, change prices, pause sales, join orders, order from suppliers, send tracking numbers, answer inquiries and look after buyers.
- What reaches a shop, a supplier or a buyer, and what cannot be taken back, shows a card first: which products or orders, the price before and after, the whole reply. Nothing happens until you allow it, and when something changed in the meantime nothing is done and a new card is shown.
- Order sheets, carrier files and store files the AI makes are saved to your downloads folder.
- The AI can read the shop's day in numbers, the purchase orders and what is set up, and it sees names instead of internal numbers.
- A product found by the AI needs only the address of its page. The page is read for the price, the options and the minimum quantity.
- This needs the app version that lets the AI use plugin tools. In an earlier version, and for AI outside the app, looking things up, adding product candidates, product texts and reply drafts work as before.

## 0.1.0

- First release. One screen for a shop's day, laid out like a shop ERP with its own header and side menu: collect products, keep a product pool, sell in several stores, look after buyers and answer inquiries.
- Collect: read products from a product page, from Domeggook or from a supplier's Excel list, by hand or on a schedule. Pictures can be listed only after a person has allowed them.
- Product pool: several suppliers for one product, options with stock, and a cost worked out from the purchase price, shipping and today's exchange rate. The base currency follows the country you signed in from. When a supplier sells out, the next one is used.
- Sell: Shopify is connected directly with products, prices, stock, orders and tracking numbers. SmartStore, Coupang and other stores work with the Excel files of their seller centers. Order sheets for suppliers, carrier files, shipping methods and rules.
- Sales pause by themselves when a product sells out. Sending prices, ordering from suppliers, sending tracking numbers and replying always wait for a person.
- Buyers: orders from different stores put together for one person, with first-time, returning and inactive groups and a memo. Contacts are kept on this computer and erased after the years you set.
- Inquiries: Channel Talk, email, Freshdesk, Excel files and pasted text in one list, with the order, the stock and a reply draft. An inquiry can become a task in the app.
- Names, phone numbers, emails and addresses are hidden before anything is sent to AI.
- Five skills and a local MCP server let the app's AI look things up, add product candidates and write drafts. It cannot sell, buy, ship or reply.

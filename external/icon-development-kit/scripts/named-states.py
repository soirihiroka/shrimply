import os
import sys
from lxml import etree

def fix_svg_file(file_path):
    parser = etree.XMLParser(remove_blank_text=True, recover=True)
    try:
        tree = etree.parse(file_path, parser)
        root = tree.getroot()

        # Extract the GPA namespace URI dynamically
        gpa_uri = root.nsmap.get('gpa')
        if not gpa_uri:
            # If no gpa prefix exists, we define one to keep the file valid
            gpa_uri = "http://www.gpa.com/schema"
            root.nsmap['gpa'] = gpa_uri
        
        state_key = f"{{{gpa_uri}}}state"
        names_key = f"{{{gpa_uri}}}state-names"

        # 1. Determine if we have a state '1' anywhere in the file
        # Search all elements for id='1'
        has_id_1 = len(root.xpath("//*[@id='1']")) > 0
        current_state = root.get(state_key)

        # 2. Update Metadata
        state_list = ["empty", "outline"]
        if has_id_1 or current_state == "1":
            state_list.append("filled")
        
        root.set(names_key, ",".join(state_list))

        # 3. Handle the 'state' pointer
        if current_state == "0":
            root.set(state_key, "outline")
        elif current_state == "1":
            root.set(state_key, "filled")

        # 4. Global ID Rename (brute force search)
        for elem in root.xpath("//*[@id]"):
            eid = elem.get("id")
            if eid == "0":
                elem.set("id", "outline")
            elif eid == "1":
                elem.set("id", "filled")

        # 5. Save with consistent formatting
        with open(file_path, "wb") as f:
            f.write(etree.tostring(tree, pretty_print=True, xml_declaration=True, encoding="utf-8"))
        
        return True, state_list

    except Exception as e:
        return False, str(e)

def main():
    if len(sys.argv) < 2:
        print("Usage: python fix_icons.py <folder_path>")
        return

    folder = sys.argv[1]
    if not os.path.isdir(folder):
        print(f"Error: {folder} is not a directory.")
        return

    for filename in sorted(os.listdir(folder)):
        if filename.endswith(".svg"):
            path = os.path.join(folder, filename)
            success, info = fix_svg_file(path)
            if success:
                print(f"✅ {filename.ljust(20)} -> {info}")
            else:
                print(f"❌ {filename.ljust(20)} -> Error: {info}")

if __name__ == "__main__":
    main()
